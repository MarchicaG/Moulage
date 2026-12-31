//! Model-based tests of the line document (T06).
//!
//! The model keeps nodes and curves in ordered maps and checks every rule in its own naive
//! way (sets instead of pairwise scans, no packed arrays, no inverses). After every edit the
//! real document must agree with it, keep its invariants, and be restored exactly by the
//! inverse the edit returned. A second test drives the same edits through [`History`] with
//! gestures, undo and redo.

use std::collections::{BTreeMap, HashSet};

use mou_core::{
    Anchor, CurveId, CurveKind, Dirty, Document, Edit, EditError, EditLabel, GestureId, History,
    Lines, LinesError, Measurement, NodeId,
};
use proptest::prelude::*;

// ---------------------------------------------------------------------------------------------
// Model

#[derive(Clone, Debug, Default, PartialEq)]
struct Model {
    /// id -> (face, u bits, v bits)
    nodes: BTreeMap<u32, (u32, u32, u32)>,
    curves: BTreeMap<u32, (CurveKind, Vec<u32>)>,
}

fn model_anchor(at: Anchor) -> Result<(u32, u32, u32), EditError> {
    if at.u.is_nan() || at.v.is_nan() || at.u.is_infinite() || at.v.is_infinite() {
        return Err(EditError::NotFinite);
    }
    if !(at.u >= 0.0 && at.v >= 0.0 && at.u + at.v <= 1.0) {
        return Err(EditError::InvalidAnchor);
    }
    let canonical = |x: f32| if x == 0.0 { 0.0_f32 } else { x };
    Ok((
        at.face,
        canonical(at.u).to_bits(),
        canonical(at.v).to_bits(),
    ))
}

fn model_shape(nodes: &[u32]) -> Result<(), EditError> {
    if nodes.len() < 2 {
        return Err(EditError::InvalidCurve);
    }
    let closed = nodes[0] == nodes[nodes.len() - 1];
    let distinct = if closed { nodes.len() - 1 } else { nodes.len() };
    let set: HashSet<u32> = nodes[..distinct].iter().copied().collect();
    if set.len() != distinct || (closed && distinct < 3) {
        return Err(EditError::InvalidCurve);
    }
    Ok(())
}

impl Model {
    fn of(lines: &Lines) -> Self {
        let nodes = lines
            .node_ids()
            .iter()
            .zip(lines.node_anchors())
            .map(|(id, at)| (id.0, (at.face, at.u.to_bits(), at.v.to_bits())))
            .collect();
        let curves = lines
            .curves()
            .map(|c| (c.id.0, (c.kind, c.nodes.iter().map(|n| n.0).collect())))
            .collect();
        Self { nodes, curves }
    }

    fn used(&self, node: u32) -> bool {
        self.curves.values().any(|(_, nodes)| nodes.contains(&node))
    }

    /// `InvalidCurve` if a segment of `nodes` joins the same two nodes as a segment of a
    /// curve other than `skip`, compared as unordered pairs.
    fn no_shared_segment(&self, nodes: &[u32], skip: Option<u32>) -> Result<(), EditError> {
        let pair = |w: &[u32]| (w[0].min(w[1]), w[0].max(w[1]));
        let mine: HashSet<(u32, u32)> = nodes.windows(2).map(pair).collect();
        let shared = self
            .curves
            .iter()
            .filter(|&(id, _)| Some(*id) != skip)
            .any(|(_, (_, other))| other.windows(2).any(|w| mine.contains(&pair(w))));
        if shared {
            Err(EditError::InvalidCurve)
        } else {
            Ok(())
        }
    }

    fn all_exist(&self, nodes: &[u32]) -> Result<(), EditError> {
        if nodes.iter().all(|n| self.nodes.contains_key(n)) {
            Ok(())
        } else {
            Err(EditError::UnknownId)
        }
    }

    /// Applies a line edit; `Ok(true)` if it changed something.
    fn apply(&mut self, edit: &Edit) -> Result<bool, EditError> {
        const MAX: u32 = u32::MAX - 1;
        // `u32::MAX - 2` and `u32::MAX - 1` are the centres of the body (M3-T11): no line.
        const MAX_CURVE: u32 = u32::MAX - 3;
        let ids = |nodes: &[NodeId]| nodes.iter().map(|n| n.0).collect::<Vec<_>>();
        match edit {
            Edit::SetMeasurement { .. }
            | Edit::SetForm { .. }
            | Edit::SetEase { .. }
            | Edit::SetFabric { .. }
            | Edit::AddPiece { .. }
            | Edit::RemovePiece { .. }
            | Edit::SetPieceName { .. }
            | Edit::SetPieceCopies { .. }
            | Edit::SetEdgeAllowance { .. }
            | Edit::SetCurveDrop { .. }
            | Edit::SetSymmetry { .. }
            | Edit::SetEdgeCentre { .. }
            | Edit::SetEdgeSpread { .. }
            | Edit::SetEdgeGathered { .. }
            | Edit::SetHemFan { .. }
            | Edit::SetClosure { .. }
            | Edit::SetSlit { .. }
            | Edit::SetPocket { .. }
            | Edit::SetBand { .. }
            | Edit::SetFacing { .. }
            | Edit::SetCollar { .. }
            | Edit::SetCuff { .. }
            | Edit::SetElastic { .. }
            | Edit::SetFlounce { .. }
            | Edit::ReplaceDocument { .. } => unreachable!("not a line edit"),
            Edit::AddNode { id, at } => {
                if id.0 > MAX {
                    return Err(EditError::OutOfRange);
                }
                let at = model_anchor(*at)?;
                if self.nodes.contains_key(&id.0) {
                    return Err(EditError::IdInUse);
                }
                self.nodes.insert(id.0, at);
                Ok(true)
            }
            Edit::RemoveNode { id } => {
                if !self.nodes.contains_key(&id.0) {
                    return Err(EditError::UnknownId);
                }
                if self.used(id.0) {
                    return Err(EditError::IdInUse);
                }
                self.nodes.remove(&id.0);
                Ok(true)
            }
            Edit::MoveNode { id, at } => {
                let at = model_anchor(*at)?;
                let slot = self.nodes.get_mut(&id.0).ok_or(EditError::UnknownId)?;
                let changed = *slot != at;
                *slot = at;
                Ok(changed)
            }
            Edit::AddCurve { id, kind, nodes } => {
                if id.0 > MAX_CURVE {
                    return Err(EditError::OutOfRange);
                }
                let nodes = ids(nodes);
                model_shape(&nodes)?;
                if self.curves.contains_key(&id.0) {
                    return Err(EditError::IdInUse);
                }
                self.all_exist(&nodes)?;
                self.no_shared_segment(&nodes, None)?;
                self.curves.insert(id.0, (*kind, nodes));
                Ok(true)
            }
            Edit::RemoveCurve { id } => self
                .curves
                .remove(&id.0)
                .map(|_| true)
                .ok_or(EditError::UnknownId),
            Edit::SetCurveNodes { id, nodes } => {
                let nodes = ids(nodes);
                model_shape(&nodes)?;
                if !self.curves.contains_key(&id.0) {
                    return Err(EditError::UnknownId);
                }
                self.all_exist(&nodes)?;
                if self.curves[&id.0].1 == nodes {
                    return Ok(false);
                }
                self.no_shared_segment(&nodes, Some(id.0))?;
                self.curves.get_mut(&id.0).expect("checked above").1 = nodes;
                Ok(true)
            }
            Edit::SetCurveKind { id, kind } => {
                let slot = &mut self.curves.get_mut(&id.0).ok_or(EditError::UnknownId)?.0;
                let changed = slot != kind;
                *slot = *kind;
                Ok(changed)
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Strategies

const NODE_POOL: u32 = 8;
const CURVE_POOL: u32 = 5;

fn node_id() -> impl Strategy<Value = NodeId> {
    prop_oneof![
        20 => (0..NODE_POOL).prop_map(NodeId),
        1 => Just(NodeId::MAX),
        1 => Just(NodeId(u32::MAX)),
    ]
}

fn curve_id() -> impl Strategy<Value = CurveId> {
    prop_oneof![
        20 => (0..CURVE_POOL).prop_map(CurveId),
        1 => Just(CurveId::MAX),
        1 => Just(CurveId::CENTRE_FRONT),
        1 => Just(CurveId::CENTRE_BACK),
        1 => Just(CurveId(u32::MAX)),
    ]
}

fn coord() -> impl Strategy<Value = f32> {
    prop_oneof![
        8 => prop::sample::select(vec![0.0, -0.0, 0.125, 0.25, 0.5, 0.75, 1.0, 0.3]),
        1 => prop::sample::select(vec![-0.25, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.5]),
    ]
}

/// Mostly valid anchors (with `-0.0` now and then), sometimes anything.
fn anchor() -> impl Strategy<Value = Anchor> {
    let fraction = prop::sample::select(vec![0.0_f32, -0.0, 0.25, 0.5, 1.0]);
    let valid = (0..4u32, fraction.clone(), fraction).prop_map(|(face, a, b)| {
        let u = a.abs() * 0.75;
        Anchor {
            face,
            u: if a.is_sign_negative() { -0.0 } else { u },
            v: b * (1.0 - u),
        }
    });
    let any = (0..4u32, coord(), coord()).prop_map(|(face, u, v)| Anchor { face, u, v });
    prop_oneof![4 => valid, 1 => any]
}

/// Mostly well-formed node lists (distinct, sometimes closed), sometimes anything.
fn node_list() -> impl Strategy<Value = Vec<NodeId>> {
    let distinct = prop::sample::subsequence((0..NODE_POOL).collect::<Vec<_>>(), 2..6)
        .prop_shuffle()
        .prop_map(|v| v.into_iter().map(NodeId).collect::<Vec<_>>());
    let closed = distinct.clone().prop_map(|mut v| {
        v.push(v[0]);
        v
    });
    let any = prop::collection::vec((0..NODE_POOL).prop_map(NodeId), 0..6);
    prop_oneof![4 => distinct, 2 => closed, 1 => any]
}

fn kind() -> impl Strategy<Value = CurveKind> {
    prop_oneof![Just(CurveKind::Spline), Just(CurveKind::Geodesic)]
}

fn line_edit() -> impl Strategy<Value = Edit> {
    prop_oneof![
        5 => (node_id(), anchor()).prop_map(|(id, at)| Edit::AddNode { id, at }),
        2 => node_id().prop_map(|id| Edit::RemoveNode { id }),
        4 => (node_id(), anchor()).prop_map(|(id, at)| Edit::MoveNode { id, at }),
        4 => (curve_id(), kind(), node_list())
            .prop_map(|(id, kind, nodes)| Edit::AddCurve { id, kind, nodes }),
        2 => curve_id().prop_map(|id| Edit::RemoveCurve { id }),
        3 => (curve_id(), node_list()).prop_map(|(id, nodes)| Edit::SetCurveNodes { id, nodes }),
        2 => (curve_id(), kind()).prop_map(|(id, kind)| Edit::SetCurveKind { id, kind }),
    ]
}

fn json(doc: &Document) -> String {
    serde_json::to_string(doc).expect("documents serialize")
}

/// Nodes placed before the random edits, so that most curve edits can succeed.
const SEEDED_NODES: u32 = 6;

/// A document and its model with nodes `0..SEEDED_NODES`.
fn seeded() -> (Document, Model) {
    let mut doc = Document::default();
    let mut model = Model::default();
    for i in 0..SEEDED_NODES {
        let edit = Edit::AddNode {
            id: NodeId(i),
            at: Anchor {
                face: i,
                u: 0.125,
                v: 0.25,
            },
        };
        doc.apply(&edit)
            .expect("seed edits are valid")
            .expect("seed edits have an effect");
        model.apply(&edit).expect("seed edits are valid");
    }
    (doc, model)
}

// ---------------------------------------------------------------------------------------------
// Edits on the document

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn edits_match_model_and_inverses_restore(edits in prop::collection::vec(line_edit(), 1..80)) {
        let (mut doc, mut model) = seeded();
        for edit in &edits {
            let before = doc.clone();
            let before_json = json(&doc);
            let expected = model.apply(edit);
            let result = doc.apply(edit);
            match (&result, expected) {
                (Err(err), Err(want)) => {
                    prop_assert_eq!(*err, want, "{:?}", edit);
                    prop_assert_eq!(&doc, &before);
                    prop_assert_eq!(json(&doc), before_json.clone());
                }
                (Ok(None), Ok(false)) => {
                    prop_assert_eq!(&doc, &before);
                    prop_assert_eq!(json(&doc), before_json.clone());
                }
                (Ok(Some(applied)), Ok(true)) => {
                    prop_assert_eq!(applied.dirty, Dirty::LINES);
                    doc.lines.check_invariants().unwrap();
                    let after = doc.clone();
                    // The inverse restores the previous document exactly...
                    let mut back = after.clone();
                    let undo = back.apply(&applied.inverse).unwrap().unwrap();
                    prop_assert_eq!(&back, &before);
                    prop_assert_eq!(json(&back), before_json.clone());
                    // ...and its own inverse redoes the edit.
                    back.apply(&undo.inverse).unwrap().unwrap();
                    prop_assert_eq!(&back, &after);
                    prop_assert_eq!(json(&back), json(&after));
                }
                (got, want) => prop_assert!(false, "{edit:?}: got {got:?}, model {want:?}"),
            }
            prop_assert_eq!(Model::of(&doc.lines), model.clone());
        }
        // The final document survives a JSON round trip.
        let back: Document = serde_json::from_str(&json(&doc)).unwrap();
        prop_assert_eq!(&back, &doc);
    }
}

// ---------------------------------------------------------------------------------------------
// Edits through the history

#[derive(Clone, Debug)]
enum Op {
    Edit(Edit, Option<u32>),
    Close,
    Cancel(u32),
    Undo,
    Redo,
}

fn op() -> impl Strategy<Value = Op> {
    let measurement =
        prop::sample::select(vec![700.0, 720.0, 750.0]).prop_map(|value_mm| Edit::SetMeasurement {
            key: Measurement::Waist,
            value_mm,
        });
    let edit = prop_oneof![12 => line_edit(), 1 => measurement];
    prop_oneof![
        12 => (edit, prop::option::of(0..3u32)).prop_map(|(e, g)| Op::Edit(e, g)),
        2 => Just(Op::Close),
        1 => (0..3u32).prop_map(Op::Cancel),
        3 => Just(Op::Undo),
        2 => Just(Op::Redo),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn history_with_line_edits_stays_consistent(ops in prop::collection::vec(op(), 1..100)) {
        let (initial, _) = seeded();
        let mut doc = initial.clone();
        let mut history = History::new(&doc);
        for op in ops {
            let before = doc.clone();
            match op {
                Op::Edit(edit, gesture) => {
                    if history.apply(&mut doc, edit, gesture.map(GestureId)).is_err() {
                        prop_assert_eq!(&doc, &before);
                    }
                }
                Op::Close => history.close_gesture(),
                Op::Cancel(g) => {
                    history.cancel_gesture(&mut doc, GestureId(g));
                }
                Op::Undo => {
                    history.undo(&mut doc);
                }
                Op::Redo => {
                    history.redo(&mut doc);
                }
            }
            doc.lines.check_invariants().unwrap();
            prop_assert!(history.verify(&doc));
            prop_assert!(!history.take_repaired(), "an inverse failed");
        }
        // Redo everything, then undo and redo the whole history.
        while history.redo(&mut doc).is_some() {}
        let last = doc.clone();
        while history.undo(&mut doc).is_some() {
            doc.lines.check_invariants().unwrap();
        }
        prop_assert_eq!(&doc, &initial);
        while history.redo(&mut doc).is_some() {}
        prop_assert_eq!(&doc, &last);
        prop_assert!(!history.take_repaired());
    }
}

// ---------------------------------------------------------------------------------------------
// Targeted tests

fn at(face: u32, u: f32, v: f32) -> Anchor {
    Anchor { face, u, v }
}

fn nodes(list: &[u32]) -> Vec<NodeId> {
    list.iter().map(|&i| NodeId(i)).collect()
}

fn apply(history: &mut History, doc: &mut Document, edit: Edit, gesture: u32, label: EditLabel) {
    history
        .apply_labeled(doc, edit, Some(GestureId(gesture)), Some(label))
        .expect("scenario edits are valid");
}

/// Two lines sharing node 2: curve 10 = [1, 2] and curve 11 = [2, 3], drawn in two gestures.
fn two_lines() -> (Document, History) {
    let mut doc = Document::default();
    let mut history = History::new(&doc);
    let draw = EditLabel::DrawLine;
    for (id, a) in [(1, at(5, 0.1, 0.2)), (2, at(6, 0.3, 0.3))] {
        let edit = Edit::AddNode {
            id: NodeId(id),
            at: a,
        };
        apply(&mut history, &mut doc, edit, 1, draw);
    }
    let curve = Edit::AddCurve {
        id: CurveId(10),
        kind: CurveKind::Spline,
        nodes: nodes(&[1, 2]),
    };
    apply(&mut history, &mut doc, curve, 1, draw);
    history.close_gesture();
    let node = Edit::AddNode {
        id: NodeId(3),
        at: at(7, 0.0, 1.0),
    };
    apply(&mut history, &mut doc, node, 2, draw);
    let curve = Edit::AddCurve {
        id: CurveId(11),
        kind: CurveKind::Geodesic,
        nodes: nodes(&[2, 3]),
    };
    apply(&mut history, &mut doc, curve, 2, draw);
    history.close_gesture();
    (doc, history)
}

#[test]
fn undo_and_redo_of_a_deletion_keep_ids() {
    let (mut doc, mut history) = two_lines();
    assert_eq!(history.undo_steps(), 2);
    let drawn = doc.clone();

    // Node 2 is a junction: it cannot go while a curve uses it.
    assert_eq!(
        history.apply(&mut doc, Edit::RemoveNode { id: NodeId(2) }, None),
        Err(EditError::IdInUse)
    );
    // Delete line 10 and its node that no other line uses, as one gesture.
    let delete = EditLabel::DeleteLine;
    apply(
        &mut history,
        &mut doc,
        Edit::RemoveCurve { id: CurveId(10) },
        3,
        delete,
    );
    apply(
        &mut history,
        &mut doc,
        Edit::RemoveNode { id: NodeId(1) },
        3,
        delete,
    );
    history.close_gesture();
    let deleted = doc.clone();
    assert_eq!(doc.lines.node_ids(), &nodes(&[2, 3])[..]);
    assert_eq!(doc.lines.curve_ids(), &[CurveId(11)]);
    assert_eq!(history.undo_steps(), 3);
    assert_eq!(history.undo_label(), Some(delete));
    assert_eq!(history.rebuild(history.undo_len()), doc);

    assert!(history.undo(&mut doc).is_some());
    assert_eq!(doc, drawn);
    let line = doc.lines.curve(CurveId(10)).unwrap();
    assert_eq!(line.nodes, &nodes(&[1, 2])[..]);
    assert_eq!(line.kind, CurveKind::Spline);
    assert_eq!(doc.lines.node(NodeId(1)), Some(at(5, 0.1, 0.2)));
    assert_eq!(doc.lines.curve_index(CurveId(10)), Some(0));
    assert_eq!(history.rebuild(history.undo_len()), doc);

    assert!(history.redo(&mut doc).is_some());
    assert_eq!(doc, deleted);
    assert_eq!(history.rebuild(history.undo_len()), doc);
    assert!(!history.take_repaired());
}

#[test]
fn node_drag_merges_into_one_entry() {
    let (mut doc, mut history) = two_lines();
    let entries = history.undo_len();
    let start = doc.clone();
    for i in 1..=10u8 {
        let edit = Edit::MoveNode {
            id: NodeId(2),
            at: at(8, f32::from(i) / 20.0, 0.25),
        };
        apply(&mut history, &mut doc, edit, 4, EditLabel::MoveNode);
    }
    assert_eq!(history.undo_len(), entries + 1);
    assert_eq!(doc.lines.node(NodeId(2)), Some(at(8, 0.5, 0.25)));
    history.close_gesture();
    history.undo(&mut doc);
    assert_eq!(doc, start);
}

#[test]
fn bend_gesture_is_one_step() {
    // Bend: insert a node into a curve, then drag it.
    let (mut doc, mut history) = two_lines();
    let start = doc.clone();
    let bend = EditLabel::BendLine;
    let node = Edit::AddNode {
        id: NodeId(4),
        at: at(9, 0.2, 0.2),
    };
    apply(&mut history, &mut doc, node, 5, bend);
    let set = Edit::SetCurveNodes {
        id: CurveId(11),
        nodes: nodes(&[2, 4, 3]),
    };
    apply(&mut history, &mut doc, set, 5, bend);
    for i in 1..5u8 {
        let edit = Edit::MoveNode {
            id: NodeId(4),
            at: at(9, 0.2, f32::from(i) / 10.0),
        };
        apply(&mut history, &mut doc, edit, 5, EditLabel::MoveNode);
    }
    history.close_gesture();
    assert_eq!(history.undo_steps(), 3);
    assert_eq!(history.undo_label(), Some(bend));
    assert_eq!(
        doc.lines.curve(CurveId(11)).unwrap().nodes,
        &nodes(&[2, 4, 3])[..]
    );
    history.undo(&mut doc);
    assert_eq!(doc, start);
}

// ---------------------------------------------------------------------------------------------
// JSON

const PLAN_JSON: &str = r#"{"nodes":[{"id":1,"face":7,"u":0.2,"v":0.3},{"id":3,"face":8,"u":0.0,"v":1.0}],"curves":[{"id":2,"kind":"spline","nodes":[1,3]}]}"#;

#[test]
fn lines_json_shape_round_trips() {
    let lines: Lines = serde_json::from_str(PLAN_JSON).unwrap();
    assert_eq!(lines.node_ids(), &nodes(&[1, 3])[..]);
    assert_eq!(lines.node(NodeId(1)), Some(at(7, 0.2, 0.3)));
    let curve = lines.curve(CurveId(2)).unwrap();
    assert_eq!(curve.kind, CurveKind::Spline);
    assert_eq!(curve.nodes, &nodes(&[1, 3])[..]);
    assert_eq!(serde_json::to_string(&lines).unwrap(), PLAN_JSON);
}

#[test]
fn document_json_round_trips() {
    let (doc, _) = two_lines();
    let text = json(&doc);
    assert!(
        text.contains(r#""lines":{"nodes":[{"id":1,"face":5,"#),
        "{text}"
    );
    let back: Document = serde_json::from_str(&text).unwrap();
    assert_eq!(back, doc);
    assert_eq!(json(&back), text);
}

#[test]
fn document_without_lines_is_empty() {
    let text = json(&Document::default()).replace(r#","lines":{"nodes":[],"curves":[]}"#, "");
    assert!(!text.contains("lines"), "{text}");
    let doc: Document = serde_json::from_str(&text).unwrap();
    assert!(doc.lines.is_empty());
}

#[test]
fn negative_zero_is_read_as_zero() {
    let lines: Lines =
        serde_json::from_str(r#"{"nodes":[{"id":1,"face":0,"u":-0.0,"v":0.5}],"curves":[]}"#)
            .unwrap();
    assert_eq!(
        lines.node(NodeId(1)).unwrap().u.to_bits(),
        0.0_f32.to_bits()
    );
    lines.check_invariants().unwrap();
}

#[test]
fn malformed_lines_are_rejected() {
    let node = |id: u32| format!(r#"{{"id":{id},"face":0,"u":0.25,"v":0.25}}"#);
    let doc = |nodes: &[String], curves: &str| {
        format!(r#"{{"nodes":[{}],"curves":[{curves}]}}"#, nodes.join(","))
    };
    let n123 = [node(1), node(2), node(3)];
    let cases = [
        // Ids out of order or repeated.
        doc(&[node(2), node(1)], ""),
        doc(&[node(1), node(1)], ""),
        doc(
            &n123,
            r#"{"id":5,"kind":"spline","nodes":[1,2]},{"id":4,"kind":"spline","nodes":[2,3]}"#,
        ),
        doc(
            &n123,
            r#"{"id":4,"kind":"spline","nodes":[1,2]},{"id":4,"kind":"spline","nodes":[2,3]}"#,
        ),
        doc(&[node(u32::MAX)], ""),
        doc(&n123, r#"{"id":4294967295,"kind":"spline","nodes":[1,2]}"#),
        // The centres of the body are not lines of the user (M3-T11).
        doc(&n123, r#"{"id":4294967293,"kind":"spline","nodes":[1,2]}"#),
        doc(&n123, r#"{"id":4294967294,"kind":"spline","nodes":[1,2]}"#),
        // Missing references and bad shapes.
        doc(&n123, r#"{"id":4,"kind":"spline","nodes":[1,9]}"#),
        doc(&n123, r#"{"id":4,"kind":"spline","nodes":[1]}"#),
        doc(&n123, r#"{"id":4,"kind":"spline","nodes":[]}"#),
        doc(&n123, r#"{"id":4,"kind":"spline","nodes":[1,1]}"#),
        doc(&n123, r#"{"id":4,"kind":"spline","nodes":[1,2,1]}"#),
        doc(&n123, r#"{"id":4,"kind":"spline","nodes":[1,2,3,2]}"#),
        // Two segments between the same two nodes, in either direction.
        doc(
            &n123,
            r#"{"id":4,"kind":"spline","nodes":[1,2]},{"id":5,"kind":"spline","nodes":[1,2]}"#,
        ),
        doc(
            &n123,
            r#"{"id":4,"kind":"spline","nodes":[1,2,3]},{"id":5,"kind":"geodesic","nodes":[3,2]}"#,
        ),
        // Bad anchors.
        doc(&[r#"{"id":1,"face":0,"u":0.75,"v":0.5}"#.into()], ""),
        doc(&[r#"{"id":1,"face":0,"u":-0.25,"v":0.5}"#.into()], ""),
        doc(&[r#"{"id":1,"face":0,"u":1e39,"v":0.0}"#.into()], ""),
        doc(&[r#"{"id":1,"face":-1,"u":0.0,"v":0.0}"#.into()], ""),
        doc(&[r#"{"id":1,"face":0,"u":null,"v":0.0}"#.into()], ""),
        doc(&[r#"{"id":1,"face":0,"u":0.0}"#.into()], ""),
        // Unknown fields, wrong kinds, missing parts.
        doc(&[r#"{"id":1,"face":0,"u":0.0,"v":0.0,"w":0}"#.into()], ""),
        doc(&n123, r#"{"id":4,"kind":"straight","nodes":[1,2]}"#),
        doc(
            &n123,
            r#"{"id":4,"kind":"spline","nodes":[1,2],"closed":true}"#,
        ),
        r#"{"nodes":[]}"#.to_owned(),
        r#"{"curves":[]}"#.to_owned(),
        r#"{"nodes":[],"curves":[],"extra":0}"#.to_owned(),
        "null".to_owned(),
    ];
    for text in cases {
        assert!(serde_json::from_str::<Lines>(&text).is_err(), "{text}");
        let full = json(&Document::default()).replace(
            r#""lines":{"nodes":[],"curves":[]}"#,
            &format!(r#""lines":{text}"#),
        );
        assert!(serde_json::from_str::<Document>(&full).is_err(), "{full}");
    }
    // The control case is accepted, so the rejections above are about the defect only.
    let good = doc(&n123, r#"{"id":4,"kind":"spline","nodes":[1,2,3,1]}"#);
    serde_json::from_str::<Lines>(&good).unwrap();
}

#[test]
fn deserialization_errors_say_what_is_wrong() {
    let err = |text: &str| serde_json::from_str::<Lines>(text).unwrap_err().to_string();
    assert!(
        err(
            r#"{"nodes":[{"id":2,"face":0,"u":0,"v":0},{"id":1,"face":0,"u":0,"v":0}],"curves":[]}"#
        )
        .contains(&LinesError::NodeOrder { id: 1 }.to_string())
    );
    assert!(
        err(r#"{"nodes":[{"id":1,"face":0,"u":0,"v":0}],"curves":[{"id":3,"kind":"geodesic","nodes":[1,2]}]}"#)
            .contains(&LinesError::Curve { id: 3, error: EditError::UnknownId }.to_string())
    );
}
