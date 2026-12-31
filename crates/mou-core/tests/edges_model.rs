//! Model-based tests of the settings of the cutting in the document (M2-T24): seam
//! allowances per piece and line, hem drops per line, pieces cut as a mirrored pair; and
//! (M3-T11) the mirror and the kind of the centre edges, the centres being lines of the
//! document only while the mirror is on; and (M3-T23) the spread ratio and the gathering of
//! an edge, which never name a centre; and (D59) the fan of an opened hem per line; and
//! (M8-T08) the closure of a line, a centre among them.
//!
//! The model keeps every setting in ordered maps, the default stored as nothing, and checks
//! every rule in its own naive way. Random edits, among them the removal and the return of
//! pieces and lines: after each one the document agrees with the model, keeps its
//! invariants, reads back from its JSON, and the inverse the edit returned restores it
//! exactly. Orphaned settings stay and are found again. A second test drives the same edits
//! through [`History`] with gestures, undo and redo.

use std::collections::{BTreeMap, BTreeSet};

use mou_core::{
    Anchor, CentreKind, Closure, ClosureFrom, ClosureKind, Copies, CurveId, CurveKind,
    DEFAULT_ALLOWANCE_MM, Document, EdgeKey, Edit, EditError, EditLabel, FlounceSpec, GestureId,
    History, MAX_ALLOWANCE_MM, MAX_DROP_MM, MAX_FAN_DEG, MAX_SPREAD, NodeId, PieceId, Slit,
};
use proptest::prelude::*;

const PIECES: u32 = 4;
const CURVES: u32 = 4;

#[derive(Clone, Debug, Default, PartialEq)]
struct Model {
    pieces: BTreeSet<u32>,
    curves: BTreeSet<u32>,
    /// (piece, curve) -> mm bits
    allowances: BTreeMap<(u32, u32), u64>,
    /// curve -> mm bits
    drops: BTreeMap<u32, u64>,
    mirrored: BTreeSet<u32>,
    symmetry: bool,
    /// (piece, centre) -> kind, the fold on the centre front stored as nothing
    centres: BTreeMap<(u32, u32), CentreKind>,
    /// (piece, curve) -> ratio bits, 1 stored as nothing
    spreads: BTreeMap<(u32, u32), u64>,
    /// (piece, curve)
    gathered: BTreeSet<(u32, u32)>,
    /// curve -> degrees bits
    fans: BTreeMap<u32, u64>,
    /// curve -> from the end, millimetres bits (`None`: the whole line)
    closures: BTreeMap<u32, (bool, Option<u64>)>,
    slits: BTreeMap<u32, (bool, Option<u64>)>,
    /// curve -> height bits
    bands: BTreeMap<u32, u64>,
    /// curve -> width bits
    facings: BTreeMap<u32, u64>,
    /// curve -> fall bits, height bits
    collars: BTreeMap<u32, u64>,
    cuffs: BTreeMap<u32, u64>,
    elastics: BTreeMap<u32, u64>,
    /// (curve, depth bits, fullness bits)
    flounce: Option<(u32, u64, u64)>,
}

/// What finishes a border, one kind beside the others.
#[derive(Clone, Copy)]
enum Finish {
    Band,
    Facing,
    Collar,
    Cuff,
    Elastic,
}

fn is_centre(curve: u32) -> bool {
    curve == u32::MAX - 2 || curve == u32::MAX - 1
}

fn model_mm(mm: f64, max: f64) -> Result<f64, EditError> {
    if mm.is_nan() || mm.is_infinite() {
        return Err(EditError::NotFinite);
    }
    if mm < 0.0 || mm > max {
        return Err(EditError::OutOfRange);
    }
    Ok(if mm == 0.0 { 0.0 } else { mm })
}

impl Model {
    fn of(doc: &Document) -> Self {
        Self {
            pieces: doc.pieces.ids().iter().map(|id| id.0).collect(),
            curves: doc.lines.curve_ids().iter().map(|id| id.0).collect(),
            allowances: doc
                .edges
                .allowances()
                .map(|(k, mm)| ((k.piece.0, k.curve.0), mm.to_bits()))
                .collect(),
            drops: doc
                .edges
                .drops()
                .map(|(c, mm)| (c.0, mm.to_bits()))
                .collect(),
            mirrored: doc.mirrored.ids().iter().map(|id| id.0).collect(),
            symmetry: doc.symmetry,
            centres: doc
                .edges
                .centres()
                .map(|(k, kind)| ((k.piece.0, k.curve.0), kind))
                .collect(),
            spreads: doc
                .edges
                .spreads()
                .map(|(k, r)| ((k.piece.0, k.curve.0), r.to_bits()))
                .collect(),
            gathered: doc
                .edges
                .gathered_edges()
                .iter()
                .map(|k| (k.piece.0, k.curve.0))
                .collect(),
            fans: doc.edges.fans().map(|(c, d)| (c.0, d.to_bits())).collect(),
            closures: doc
                .edges
                .closures()
                .iter()
                .map(|(c, closure)| (c.0, model_closure(closure)))
                .collect(),
            slits: doc
                .edges
                .closures()
                .slits()
                .map(|(c, slit)| (c.0, model_closure(slit.closure())))
                .collect(),
            bands: doc
                .edges
                .bands()
                .iter()
                .map(|(c, mm)| (c.0, mm.to_bits()))
                .collect(),
            flounce: (doc.edges.flounces().one())
                .map(|r| (r.on.0, r.spec.depth_mm.to_bits(), r.spec.fullness.to_bits())),
            facings: doc
                .edges
                .bands()
                .facings()
                .map(|(c, mm)| (c.0, mm.to_bits()))
                .collect(),
            collars: (doc.edges.bands().collars())
                .map(|(c, mm)| (c.0, mm.to_bits()))
                .collect(),
            elastics: (doc.edges.bands().elastics())
                .map(|(curve, mm)| (curve.0, mm.to_bits()))
                .collect(),
            cuffs: (doc.edges.bands().cuffs())
                .map(|(c, mm)| (c.0, mm.to_bits()))
                .collect(),
        }
    }

    /// The piece exists and the line is one of the user (never a centre).
    fn user_edge(&self, edge: EdgeKey) -> Result<(u32, u32), EditError> {
        let key = (edge.piece.0, edge.curve.0);
        if self.pieces.contains(&key.0) && self.curves.contains(&key.1) {
            Ok(key)
        } else {
            Err(EditError::UnknownId)
        }
    }

    /// A line of the user, or a centre while the mirror is on.
    fn has_line(&self, curve: u32) -> bool {
        if is_centre(curve) {
            self.symmetry
        } else {
            self.curves.contains(&curve)
        }
    }

    fn set_fan(&mut self, curve: u32, deg: Option<f64>) -> Result<bool, EditError> {
        if let Some(d) = deg {
            if d.is_nan() || d.is_infinite() {
                return Err(EditError::NotFinite);
            }
            if d <= 0.0 || d > MAX_FAN_DEG {
                return Err(EditError::OutOfRange);
            }
        }
        if !self.curves.contains(&curve) {
            return Err(EditError::UnknownId);
        }
        let new = deg.map(f64::to_bits);
        let old = match new {
            Some(bits) => self.fans.insert(curve, bits),
            None => self.fans.remove(&curve),
        };
        Ok(old != new)
    }

    fn set_closure(&mut self, curve: u32, closure: Option<Closure>) -> Result<bool, EditError> {
        if let Some(mm) = closure.and_then(|c| c.mm) {
            if mm.is_nan() || mm.is_infinite() {
                return Err(EditError::NotFinite);
            }
            if mm <= 0.0 {
                return Err(EditError::OutOfRange);
            }
        }
        if !self.has_line(curve) {
            return Err(EditError::UnknownId);
        }
        let new = closure.map(model_closure);
        let old = match new {
            Some(closure) => self.closures.insert(curve, closure),
            None => self.closures.remove(&curve),
        };
        Ok(old != new)
    }

    fn set_slit(&mut self, curve: u32, slit: Option<Slit>) -> Result<bool, EditError> {
        let closure = slit.map(Slit::closure);
        if let Some(mm) = closure.and_then(|c| c.mm) {
            if mm.is_nan() || mm.is_infinite() {
                return Err(EditError::NotFinite);
            }
            if mm <= 0.0 {
                return Err(EditError::OutOfRange);
            }
        }
        if !self.has_line(curve) {
            return Err(EditError::UnknownId);
        }
        let new = closure.map(model_closure);
        let old = match new {
            Some(closure) => self.slits.insert(curve, closure),
            None => self.slits.remove(&curve),
        };
        Ok(old != new)
    }

    fn set_band(&mut self, curve: u32, mm: Option<f64>, of: Finish) -> Result<bool, EditError> {
        let limits = match of {
            Finish::Band => 20.0..=80.0,
            Finish::Facing => 30.0..=80.0,
            Finish::Collar => 40.0..=60.0,
            Finish::Cuff => 30.0..=100.0,
            Finish::Elastic => 10.0..=50.0,
        };
        if let Some(mm) = mm {
            if mm.is_nan() || mm.is_infinite() {
                return Err(EditError::NotFinite);
            }
            if !limits.contains(&mm) {
                return Err(EditError::OutOfRange);
            }
        }
        // A centre has none.
        if !self.curves.contains(&curve) {
            return Err(EditError::UnknownId);
        }
        let all = match of {
            Finish::Band => &mut self.bands,
            Finish::Facing => &mut self.facings,
            Finish::Collar => &mut self.collars,
            Finish::Cuff => &mut self.cuffs,
            Finish::Elastic => &mut self.elastics,
        };
        let new = mm.map(f64::to_bits);
        let old = match new {
            Some(bits) => all.insert(curve, bits),
            None => all.remove(&curve),
        };
        Ok(old != new)
    }

    /// One for the whole garment, on a line that may not exist.
    fn set_flounce(&mut self, curve: u32, flounce: Option<FlounceSpec>) -> Result<bool, EditError> {
        let within = |r: FlounceSpec| {
            (50.0..=150.0).contains(&r.depth_mm) && (1.5..=3.0).contains(&r.fullness)
        };
        if flounce.is_some_and(|r| !within(r)) || flounce.is_some() && curve == u32::MAX {
            return Err(EditError::OutOfRange);
        }
        let new = flounce.map(|r| (curve, r.depth_mm.to_bits(), r.fullness.to_bits()));
        Ok(std::mem::replace(&mut self.flounce, new) != new)
    }

    /// `Ok(true)` if the edit changed something.
    fn apply(&mut self, edit: &Edit) -> Result<bool, EditError> {
        match *edit {
            Edit::SetEdgeAllowance { edge, mm } => {
                let mm = mm.map(|mm| model_mm(mm, MAX_ALLOWANCE_MM)).transpose()?;
                if !self.pieces.contains(&edge.piece.0) || !self.has_line(edge.curve.0) {
                    return Err(EditError::UnknownId);
                }
                let key = (edge.piece.0, edge.curve.0);
                let new = mm
                    .filter(|&mm| mm != DEFAULT_ALLOWANCE_MM)
                    .map(f64::to_bits);
                let old = self.allowances.get(&key).copied();
                match new {
                    Some(bits) => self.allowances.insert(key, bits),
                    None => self.allowances.remove(&key),
                };
                Ok(old != new)
            }
            Edit::SetCurveDrop { curve, mm } => {
                let mm = model_mm(mm, MAX_DROP_MM)?;
                if !self.curves.contains(&curve.0) {
                    return Err(EditError::UnknownId);
                }
                let new = (mm != 0.0).then_some(mm.to_bits());
                let old = self.drops.get(&curve.0).copied();
                match new {
                    Some(bits) => self.drops.insert(curve.0, bits),
                    None => self.drops.remove(&curve.0),
                };
                Ok(old != new)
            }
            Edit::SetPieceCopies { id, copies } => {
                if !self.pieces.contains(&id.0) {
                    return Err(EditError::UnknownId);
                }
                Ok(match copies {
                    Copies::One => self.mirrored.remove(&id.0),
                    Copies::MirroredPair => self.mirrored.insert(id.0),
                })
            }
            Edit::SetSymmetry { on } => Ok(std::mem::replace(&mut self.symmetry, on) != on),
            Edit::SetEdgeCentre { edge, kind } => {
                let (piece, curve) = (edge.piece.0, edge.curve.0);
                if !is_centre(curve) {
                    return Err(EditError::OutOfRange);
                }
                if !self.pieces.contains(&piece) || !self.symmetry {
                    return Err(EditError::UnknownId);
                }
                let front_fold = curve == u32::MAX - 2 && kind == Some(CentreKind::Fold);
                let new = if front_fold { None } else { kind };
                let old = match new {
                    Some(kind) => self.centres.insert((piece, curve), kind),
                    None => self.centres.remove(&(piece, curve)),
                };
                Ok(old != new)
            }
            Edit::SetEdgeSpread { edge, ratio } => {
                if let Some(r) = ratio {
                    if r.is_nan() || r.is_infinite() {
                        return Err(EditError::NotFinite);
                    }
                    if r < 1.0 || r > MAX_SPREAD {
                        return Err(EditError::OutOfRange);
                    }
                }
                let key = self.user_edge(edge)?;
                let new = ratio
                    .filter(|&r| r.to_bits() != 1.0_f64.to_bits())
                    .map(f64::to_bits);
                let old = match new {
                    Some(bits) => self.spreads.insert(key, bits),
                    None => self.spreads.remove(&key),
                };
                Ok(old != new)
            }
            Edit::SetEdgeGathered { edge, on } => {
                let key = self.user_edge(edge)?;
                Ok(if on {
                    self.gathered.insert(key)
                } else {
                    self.gathered.remove(&key)
                })
            }
            Edit::SetHemFan { curve, deg } => self.set_fan(curve.0, deg),
            Edit::SetClosure { curve, closure } => self.set_closure(curve.0, closure),
            Edit::SetSlit { curve, slit } => self.set_slit(curve.0, slit),
            Edit::SetBand { curve, mm } => self.set_band(curve.0, mm, Finish::Band),
            Edit::SetFacing { curve, mm } => self.set_band(curve.0, mm, Finish::Facing),
            Edit::SetCollar { curve, mm } => self.set_band(curve.0, mm, Finish::Collar),
            Edit::SetCuff { curve, mm } => self.set_band(curve.0, mm, Finish::Cuff),
            Edit::SetElastic { curve, mm } => self.set_band(curve.0, mm, Finish::Elastic),
            Edit::SetFlounce { curve, flounce } => self.set_flounce(curve.0, flounce),
            // The settings stay: orphans (D39).
            Edit::RemovePiece { id } => known(self.pieces.remove(&id.0)),
            Edit::AddPiece { id, .. } => free(self.pieces.insert(id.0)),
            Edit::RemoveCurve { id } => known(self.curves.remove(&id.0)),
            Edit::AddCurve { id, .. } => free(self.curves.insert(id.0)),
            _ => unreachable!("not generated"),
        }
    }
}

fn model_closure(closure: Closure) -> (bool, Option<u64>) {
    (
        closure.from == ClosureFrom::End,
        closure.mm.map(f64::to_bits),
    )
}

fn zip(from: ClosureFrom, mm: Option<f64>) -> Closure {
    Closure {
        from,
        mm,
        kind: ClosureKind::Zip,
    }
}

fn known(removed: bool) -> Result<bool, EditError> {
    if removed {
        Ok(true)
    } else {
        Err(EditError::UnknownId)
    }
}

fn free(inserted: bool) -> Result<bool, EditError> {
    if inserted {
        Ok(true)
    } else {
        Err(EditError::IdInUse)
    }
}

fn anchor(face: u32) -> Anchor {
    Anchor {
        face,
        u: 0.25,
        v: 0.25,
    }
}

/// Pieces `0..PIECES`, curves `0..CURVES` (curve `c` from node `c` to node `c + 1`).
fn start() -> Document {
    let mut doc = Document::default();
    // One node more: the unknown curve `CURVES` can be added.
    for n in 0..=CURVES + 1 {
        doc.apply(&Edit::AddNode {
            id: NodeId(n),
            at: anchor(n),
        })
        .expect("a new node");
    }
    for c in 0..CURVES {
        doc.apply(&add_curve(c)).expect("a new curve");
    }
    for p in 0..PIECES {
        doc.apply(&add_piece(p)).expect("a new piece");
    }
    doc
}

fn add_curve(c: u32) -> Edit {
    Edit::AddCurve {
        id: CurveId(c),
        kind: CurveKind::Geodesic,
        nodes: vec![NodeId(c), NodeId(c + 1)],
    }
}

fn add_piece(p: u32) -> Edit {
    Edit::AddPiece {
        id: PieceId(p),
        seed: anchor(p),
        name: Box::default(),
    }
}

fn millimetres() -> impl Strategy<Value = f64> {
    prop_oneof![
        3 => (0_u32..=60).prop_map(f64::from),
        1 => Just(DEFAULT_ALLOWANCE_MM),
        1 => Just(-0.0),
        1 => Just(0.0),
        1 => Just(-1.0),
        1 => Just(f64::NAN),
        1 => Just(f64::INFINITY),
        // Any value: `serde_json` reads every `f64` back bit for bit (`float_roundtrip`).
        1 => 0.0..=MAX_DROP_MM,
        1 => Just(MAX_DROP_MM),
    ]
}

/// An id of the document, or one past them (unknown).
fn id(n: u32) -> impl Strategy<Value = u32> {
    0..=n
}

/// A line of the document, one past them, or a centre of the body.
fn line(n: u32) -> impl Strategy<Value = u32> {
    prop_oneof![
        4 => id(n),
        1 => Just(CurveId::CENTRE_FRONT.0),
        1 => Just(CurveId::CENTRE_BACK.0),
    ]
}

fn centre_kind() -> impl Strategy<Value = Option<CentreKind>> {
    prop_oneof![
        Just(None),
        Just(Some(CentreKind::Fold)),
        Just(Some(CentreKind::Seam)),
        Just(Some(CentreKind::Open)),
    ]
}

fn ratios() -> impl Strategy<Value = f64> {
    prop_oneof![
        3 => 1.0..=MAX_SPREAD,
        1 => Just(1.0),
        1 => Just(MAX_SPREAD),
        1 => Just(MAX_SPREAD + f64::EPSILON * 8.0),
        1 => Just(0.999_999),
        1 => Just(0.0),
        1 => Just(-1.5),
        1 => Just(f64::NAN),
        1 => Just(f64::INFINITY),
        1 => Just(f64::NEG_INFINITY),
        1 => (1_u32..=12).prop_map(|k| f64::from(k) * 0.5),
    ]
}

fn degrees() -> impl Strategy<Value = f64> {
    prop_oneof![
        3 => 0.0..=MAX_FAN_DEG,
        1 => (1_u32..=8).prop_map(|k| f64::from(k) * 45.0),
        1 => Just(MAX_FAN_DEG),
        1 => Just(MAX_FAN_DEG.next_up()),
        1 => Just(f64::MIN_POSITIVE),
        1 => Just(0.0),
        1 => Just(-0.0),
        1 => Just(-45.0),
        1 => Just(f64::NAN),
        1 => Just(f64::INFINITY),
    ]
}

fn closures() -> impl Strategy<Value = Closure> {
    (
        any::<bool>(),
        proptest::option::weighted(0.8, millimetres()),
    )
        .prop_map(|(end, mm)| {
            let from = if end {
                ClosureFrom::End
            } else {
                ClosureFrom::Start
            };
            zip(from, mm)
        })
}

/// Millimetres from `least` to `most`, a hair beyond them, and none at all.
fn near(least: f64, most: f64) -> impl Strategy<Value = f64> {
    prop_oneof![
        6 => least..=most,
        1 => prop_oneof![Just(least), Just(most), Just(least - 0.001), Just(most + 0.001)],
        1 => prop_oneof![Just(0.0), Just(-40.0), Just(f64::NAN), Just(f64::INFINITY)],
    ]
}

fn heights() -> impl Strategy<Value = f64> {
    near(20.0, 80.0)
}

fn edge_key(piece: u32, curve: u32) -> EdgeKey {
    EdgeKey {
        piece: PieceId(piece),
        curve: CurveId(curve),
    }
}

fn elastic() -> impl Strategy<Value = Edit> {
    let mm = proptest::option::weighted(0.8, near(10.0, 50.0));
    (line(CURVES), mm).prop_map(|(curve, mm)| Edit::SetElastic {
        curve: CurveId(curve),
        mm,
    })
}

fn edit() -> impl Strategy<Value = Edit> {
    prop_oneof![
        4 => (id(PIECES), line(CURVES), proptest::option::weighted(0.8, millimetres())).prop_map(
            |(piece, curve, mm)| Edit::SetEdgeAllowance {
                edge: EdgeKey {
                    piece: PieceId(piece),
                    curve: CurveId(curve),
                },
                mm,
            }
        ),
        3 => (id(CURVES), millimetres()).prop_map(|(curve, mm)| Edit::SetCurveDrop {
            curve: CurveId(curve),
            mm,
        }),
        2 => (id(PIECES), any::<bool>()).prop_map(|(p, pair)| Edit::SetPieceCopies {
            id: PieceId(p),
            copies: if pair { Copies::MirroredPair } else { Copies::One },
        }),
        1 => id(PIECES).prop_map(|p| Edit::RemovePiece { id: PieceId(p) }),
        1 => id(PIECES).prop_map(add_piece),
        1 => id(CURVES).prop_map(|c| Edit::RemoveCurve { id: CurveId(c) }),
        1 => id(CURVES).prop_map(add_curve),
        2 => any::<bool>().prop_map(|on| Edit::SetSymmetry { on }),
        3 => (id(PIECES), line(CURVES), centre_kind()).prop_map(|(piece, curve, kind)| {
            Edit::SetEdgeCentre {
                edge: EdgeKey {
                    piece: PieceId(piece),
                    curve: CurveId(curve),
                },
                kind,
            }
        }),
        3 => (line(CURVES), proptest::option::weighted(0.8, (30.0..170.0_f64, 1.0..3.5_f64)))
            .prop_map(|(curve, flounce)| Edit::SetFlounce {
                curve: CurveId(curve),
                flounce: flounce.map(|(depth_mm, fullness)| FlounceSpec { depth_mm, fullness }),
            }),
        4 => (id(PIECES), line(CURVES), proptest::option::weighted(0.8, ratios())).prop_map(
            |(piece, curve, ratio)| Edit::SetEdgeSpread {
                edge: edge_key(piece, curve),
                ratio,
            }
        ),
        2 => (id(PIECES), line(CURVES), any::<bool>()).prop_map(|(piece, curve, on)| {
            Edit::SetEdgeGathered {
                edge: edge_key(piece, curve),
                on,
            }
        }),
        3 => (line(CURVES), proptest::option::weighted(0.8, degrees())).prop_map(
            |(curve, deg)| Edit::SetHemFan {
                curve: CurveId(curve),
                deg,
            }
        ),
        3 => (line(CURVES), proptest::option::weighted(0.8, closures())).prop_map(
            |(curve, closure)| Edit::SetClosure {
                curve: CurveId(curve),
                closure,
            }
        ),
        3 => (line(CURVES), any::<bool>(), proptest::option::weighted(0.8, millimetres())).prop_map(
            |(curve, end, mm)| {
                let from = if end { ClosureFrom::End } else { ClosureFrom::Start };
                Edit::SetSlit {
                    curve: CurveId(curve),
                    slit: mm.map(|mm| Slit { from, mm }),
                }
            }
        ),
        3 => (line(CURVES), proptest::option::weighted(0.8, heights())).prop_map(
            |(curve, mm)| Edit::SetBand {
                curve: CurveId(curve),
                mm,
            }
        ),
        3 => (line(CURVES), proptest::option::weighted(0.8, heights())).prop_map(
            |(curve, mm)| Edit::SetFacing {
                curve: CurveId(curve),
                mm,
            }
        ),
        3 => (line(CURVES), proptest::option::weighted(0.8, near(40.0, 60.0))).prop_map(
            |(curve, mm)| Edit::SetCollar {
                curve: CurveId(curve),
                mm,
            }
        ),
        3 => (line(CURVES), proptest::option::weighted(0.8, near(30.0, 100.0))).prop_map(
            |(curve, mm)| Edit::SetCuff {
                curve: CurveId(curve),
                mm,
            }
        ),
        3 => elastic(),
    ]
}

fn bits(doc: &Document) -> String {
    // The JSON compares `-0.0` and `0.0` apart, as the history must.
    serde_json::to_string(doc).expect("a document serializes")
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 256,
        ..ProptestConfig::default()
    })]

    #[test]
    fn edits_agree_with_the_model_and_invert_exactly(
        edits in proptest::collection::vec(edit(), 1..40),
    ) {
        let mut doc = start();
        let mut model = Model::of(&doc);
        for edit in &edits {
            let before = doc.clone();
            let expected = model.apply(edit);
            let got = doc.apply(edit);
            match (&expected, &got) {
                (Err(e), Err(g)) => {
                    prop_assert_eq!(e, g, "{:?}", edit);
                    prop_assert_eq!(&doc, &before);
                    model = Model::of(&doc);
                    continue;
                }
                (Ok(changed), Ok(applied)) => {
                    prop_assert_eq!(*changed, applied.is_some(), "{:?}", edit);
                    if let Some(applied) = applied {
                        let mut back = doc.clone();
                        back.apply(&applied.inverse).expect("the inverse applies");
                        prop_assert_eq!(bits(&back), bits(&before), "{:?}", edit);
                    }
                }
                _ => prop_assert!(false, "{:?}: {:?} against {:?}", edit, expected, got),
            }
            prop_assert_eq!(Model::of(&doc), model.clone(), "{:?}", edit);
            prop_assert!(doc.edges.check_invariants().is_ok());
            let read: Document = serde_json::from_str(&bits(&doc)).expect("reads back");
            prop_assert_eq!(bits(&read), bits(&doc));
        }
    }

    /// The same edits as gestures in the history, with undo and redo: every state reached
    /// is one the edits made, orphans included.
    #[test]
    fn the_history_finds_every_setting_again(
        edits in proptest::collection::vec((edit(), 0_u8..4), 1..30),
    ) {
        let mut doc = start();
        let mut history = History::new(&doc);
        let mut states = vec![bits(&doc)];
        for (k, (edit, action)) in edits.iter().enumerate() {
            match action {
                0 => {
                    history.undo(&mut doc);
                }
                1 => {
                    history.redo(&mut doc);
                }
                _ => {
                    let gesture = GestureId(u32::try_from(k / 3).expect("few"));
                    if history.apply(&mut doc, edit.clone(), Some(gesture)).is_ok() {
                        states.push(bits(&doc));
                    }
                }
            }
            prop_assert!(history.verify(&doc));
            prop_assert!(doc.edges.check_invariants().is_ok());
        }
        while history.undo(&mut doc).is_some() {}
        prop_assert_eq!(bits(&doc), states[0].clone());
        while history.redo(&mut doc).is_some() {}
        prop_assert!(history.verify(&doc));
    }
}

const FLOUNCE: FlounceSpec = FlounceSpec {
    depth_mm: 82.0,
    fullness: 2.0,
};

/// A piece and a line removed and brought back by the undo find their settings.
#[test]
fn orphans_are_found_by_the_undo() {
    let mut doc = start();
    let mut history = History::new(&doc);
    let edge = EdgeKey {
        piece: PieceId(1),
        curve: CurveId(2),
    };
    for edit in [
        Edit::SetEdgeAllowance {
            edge,
            mm: Some(20.0),
        },
        Edit::SetCurveDrop {
            curve: CurveId(2),
            mm: 400.0,
        },
        Edit::SetPieceCopies {
            id: PieceId(1),
            copies: Copies::MirroredPair,
        },
        Edit::SetEdgeSpread {
            edge,
            ratio: Some(2.5),
        },
        Edit::SetEdgeGathered { edge, on: true },
        Edit::SetHemFan {
            curve: CurveId(2),
            deg: Some(90.0),
        },
        Edit::SetClosure {
            curve: CurveId(2),
            closure: Some(zip(ClosureFrom::End, Some(220.0))),
        },
        Edit::SetBand {
            curve: CurveId(2),
            mm: Some(42.0),
        },
        Edit::SetFacing {
            curve: CurveId(2),
            mm: Some(61.0),
        },
        Edit::SetCollar {
            curve: CurveId(2),
            mm: Some(47.0),
        },
        Edit::SetCuff {
            curve: CurveId(2),
            mm: Some(63.0),
        },
        Edit::SetElastic {
            curve: CurveId(2),
            mm: Some(27.0),
        },
        Edit::SetFlounce {
            curve: CurveId(2),
            flounce: Some(FLOUNCE),
        },
    ] {
        history.apply(&mut doc, edit, None).unwrap();
    }
    let set = doc.clone();
    history
        .apply(&mut doc, Edit::RemovePiece { id: PieceId(1) }, None)
        .unwrap();
    history
        .apply(&mut doc, Edit::RemoveCurve { id: CurveId(2) }, None)
        .unwrap();
    assert_eq!(doc.edges, set.edges);
    assert_eq!(doc.mirrored, set.mirrored);
    // Saved and opened again, the orphans are still there.
    let read: Document = serde_json::from_str(&bits(&doc)).unwrap();
    assert_eq!(read, doc);
    assert_eq!(read.edges.max_curve_id(), Some(CurveId(2)));
    history.undo(&mut doc).unwrap();
    history.undo(&mut doc).unwrap();
    assert_eq!(doc, set);
    assert_eq!(
        doc.edges.closures().get(CurveId(2)),
        Some(zip(ClosureFrom::End, Some(220.0)))
    );
    assert_eq!(doc.edges.bands().get(CurveId(2)), Some(42.0));
    assert_eq!(doc.edges.bands().facing(CurveId(2)), Some(61.0));
    assert_eq!(doc.edges.bands().collar(CurveId(2)), Some(47.0));
    assert_eq!(doc.edges.bands().cuff(CurveId(2)), Some(63.0));
    assert_eq!(doc.edges.bands().elastic(CurveId(2)), Some(27.0));
    assert_eq!(doc.edges.flounces().get(CurveId(2)), Some(FLOUNCE));
    assert_eq!(doc.edges.allowance(edge), 20.0);
    assert_eq!(doc.edges.spread(edge), 2.5);
    assert!(doc.edges.gathered(edge));
    assert_eq!(doc.edges.fan(CurveId(2)), Some(90.0));
}

/// A drag of the handles is one undo step whatever its length, back to 1 leaves no step,
/// and a hem gesture that writes every piece of its line in turn is still one step.
#[test]
fn a_drag_of_the_opening_is_one_undo_step() {
    let mut doc = start();
    let mut history = History::new(&doc);
    let edge = edge_key(1, 2);
    let gesture = Some(GestureId(1));
    for k in 1..=50_u32 {
        let ratio = 1.0 + f64::from(k) * 0.1;
        let edit = Edit::SetEdgeSpread {
            edge,
            ratio: Some(ratio),
        };
        history.apply(&mut doc, edit, gesture).unwrap();
    }
    history.close_gesture();
    assert_eq!(history.undo_steps(), 1);
    assert_eq!(history.undo_len(), 1, "merged into one entry");
    assert_eq!(history.undo_label(), Some(EditLabel::SetSpread));
    assert_eq!(doc.edges.spread(edge), 1.0 + 50.0 * 0.1);
    history.undo(&mut doc).unwrap();
    assert_eq!(doc.edges.spread(edge), 1.0);
    assert!(doc.edges.is_empty());

    // Out and back to 1 in one gesture: nothing to undo.
    let mut doc = start();
    let mut history = History::new(&doc);
    for ratio in [Some(1.5), Some(2.0), Some(1.0)] {
        let edit = Edit::SetEdgeSpread { edge, ratio };
        history.apply(&mut doc, edit, Some(GestureId(2))).unwrap();
    }
    assert_eq!(history.undo_steps(), 0);
    assert_eq!(doc, start());

    // The hem of line 3 on pieces 0, 1 and 2, all written at every frame: one step.
    let mut doc = start();
    let mut history = History::new(&doc);
    for k in 1..=20_u32 {
        for piece in 0..3 {
            let edit = Edit::SetEdgeSpread {
                edge: edge_key(piece, 3),
                ratio: Some(1.0 + f64::from(k) * 0.05),
            };
            history.apply(&mut doc, edit, Some(GestureId(3))).unwrap();
        }
    }
    history.close_gesture();
    assert_eq!(history.undo_steps(), 1);
    history.undo(&mut doc).unwrap();
    assert_eq!(doc, start());
}

/// The ratio is checked before the ids, a centre is never opened nor gathered (with the
/// mirror on too), and nothing changes on a refusal.
#[test]
fn refused_openings_leave_the_document_alone() {
    let mut doc = start();
    doc.apply(&Edit::SetSymmetry { on: true }).unwrap();
    let before = doc.clone();
    let spread = |piece, curve, ratio| Edit::SetEdgeSpread {
        edge: edge_key(piece, curve),
        ratio: Some(ratio),
    };
    for (edit, err) in [
        (spread(9, 9, f64::NAN), EditError::NotFinite),
        (spread(0, 0, f64::INFINITY), EditError::NotFinite),
        (spread(0, 0, 0.5), EditError::OutOfRange),
        (spread(0, 0, -0.0), EditError::OutOfRange),
        (spread(0, 0, MAX_SPREAD.next_up()), EditError::OutOfRange),
        (spread(9, 0, 2.0), EditError::UnknownId),
        (spread(0, 9, 2.0), EditError::UnknownId),
        (
            spread(0, CurveId::CENTRE_FRONT.0, 2.0),
            EditError::UnknownId,
        ),
        (spread(0, CurveId::CENTRE_BACK.0, 2.0), EditError::UnknownId),
        (
            Edit::SetEdgeGathered {
                edge: edge_key(0, CurveId::CENTRE_BACK.0),
                on: true,
            },
            EditError::UnknownId,
        ),
        (
            Edit::SetEdgeGathered {
                edge: edge_key(9, 0),
                on: true,
            },
            EditError::UnknownId,
        ),
    ] {
        assert_eq!(doc.apply(&edit), Err(err), "{edit:?}");
        assert_eq!(doc, before);
    }
    // The bounds are inclusive; 1 is no setting.
    assert!(doc.apply(&spread(0, 0, MAX_SPREAD)).unwrap().is_some());
    assert!(doc.apply(&spread(0, 0, 1.0)).unwrap().is_some());
    assert_eq!(doc, before);
    assert_eq!(doc.apply(&spread(0, 0, 1.0)), Ok(None));
}

/// A drag of a hem fan is one undo step whatever its length, also among the other settings
/// of its gesture; back to closed (`None`, as the snap sends it) leaves no step.
#[test]
fn a_drag_of_the_hem_fan_is_one_undo_step() {
    let mut doc = start();
    let mut history = History::new(&doc);
    let curve = CurveId(3);
    for k in 1..=40_u32 {
        let deg = Some(f64::from(k) * 2.25);
        history
            .apply(&mut doc, Edit::SetHemFan { curve, deg }, Some(GestureId(1)))
            .unwrap();
        // The gesture also writes another setting at every frame: still one entry each.
        let drop = Edit::SetCurveDrop {
            curve,
            mm: f64::from(k),
        };
        history.apply(&mut doc, drop, Some(GestureId(1))).unwrap();
    }
    history.close_gesture();
    assert_eq!(history.undo_steps(), 1);
    assert_eq!(history.undo_len(), 2, "one entry per key");
    assert_eq!(history.undo_label(), Some(EditLabel::SetSpread));
    assert_eq!(doc.edges.fan(curve), Some(90.0));
    history.undo(&mut doc).unwrap();
    assert_eq!(doc.edges.fan(curve), None);
    assert_eq!(doc, start());
    history.redo(&mut doc).unwrap();
    assert_eq!(doc.edges.fan(curve), Some(90.0));

    // Out and back to closed in one gesture: nothing to undo.
    let mut doc = start();
    let mut history = History::new(&doc);
    for deg in [Some(45.0), Some(90.0), None] {
        let edit = Edit::SetHemFan { curve, deg };
        history.apply(&mut doc, edit, Some(GestureId(2))).unwrap();
    }
    assert_eq!(history.undo_steps(), 0);
    assert_eq!(doc, start());

    // From an opened hem back to where it was: nothing to undo either.
    let mut doc = start();
    doc.apply(&Edit::SetHemFan {
        curve,
        deg: Some(45.0),
    })
    .unwrap();
    let opened = doc.clone();
    let mut history = History::new(&doc);
    for deg in [None, Some(30.0), Some(45.0)] {
        let edit = Edit::SetHemFan { curve, deg };
        history.apply(&mut doc, edit, Some(GestureId(3))).unwrap();
    }
    assert_eq!(history.undo_steps(), 0);
    assert_eq!(doc, opened);
}

/// The fan is checked before the line, a centre never has one (with the mirror on too), and
/// nothing changes on a refusal.
#[test]
fn refused_fans_leave_the_document_alone() {
    let mut doc = start();
    doc.apply(&Edit::SetSymmetry { on: true }).unwrap();
    let before = doc.clone();
    let fan = |curve, deg| Edit::SetHemFan {
        curve: CurveId(curve),
        deg: Some(deg),
    };
    for (edit, err) in [
        (fan(9, f64::NAN), EditError::NotFinite),
        (fan(0, f64::INFINITY), EditError::NotFinite),
        (fan(0, f64::NEG_INFINITY), EditError::NotFinite),
        (fan(0, 0.0), EditError::OutOfRange),
        (fan(0, -0.0), EditError::OutOfRange),
        (fan(0, -45.0), EditError::OutOfRange),
        (fan(0, MAX_FAN_DEG.next_up()), EditError::OutOfRange),
        (fan(9, 90.0), EditError::UnknownId),
        (fan(CurveId::CENTRE_FRONT.0, 90.0), EditError::UnknownId),
        (fan(CurveId::CENTRE_BACK.0, 90.0), EditError::UnknownId),
        (
            Edit::SetHemFan {
                curve: CurveId::CENTRE_BACK,
                deg: None,
            },
            EditError::UnknownId,
        ),
    ] {
        assert_eq!(doc.apply(&edit), Err(err), "{edit:?}");
        assert_eq!(doc, before);
    }
    // 360 is accepted, the smallest positive too; closing a closed hem does nothing.
    assert!(doc.apply(&fan(0, MAX_FAN_DEG)).unwrap().is_some());
    assert!(doc.apply(&fan(1, f64::MIN_POSITIVE)).unwrap().is_some());
    let closed = |curve| Edit::SetHemFan {
        curve: CurveId(curve),
        deg: None,
    };
    let applied = doc.apply(&closed(0)).unwrap().unwrap();
    assert_eq!(
        applied.inverse,
        Edit::SetHemFan {
            curve: CurveId(0),
            deg: Some(MAX_FAN_DEG),
        }
    );
    doc.apply(&closed(1)).unwrap().unwrap();
    assert_eq!(doc, before);
    assert_eq!(doc.apply(&closed(1)), Ok(None));
}

/// A drag of a closure is one undo step, also when it goes on along a second line and back;
/// out and back to none leaves no step.
#[test]
fn a_drag_of_a_closure_is_one_undo_step() {
    let set = |curve, mm: Option<f64>| Edit::SetClosure {
        curve: CurveId(curve),
        closure: mm.map(|mm| zip(ClosureFrom::Start, Some(mm))),
    };
    let mut doc = start();
    let mut history = History::new(&doc);
    let gesture = Some(GestureId(1));
    for k in 1..=30_u32 {
        let mm = Some(f64::from(k) * 10.0);
        history.apply(&mut doc, set(1, mm), gesture).unwrap();
        history.apply(&mut doc, set(2, mm), gesture).unwrap();
    }
    history.close_gesture();
    assert_eq!(history.undo_steps(), 1);
    assert_eq!(history.undo_len(), 2, "one entry per line");
    assert_eq!(history.undo_label(), Some(EditLabel::SetClosure));
    let done = doc.clone();
    history.undo(&mut doc).unwrap();
    assert_eq!(doc, start());
    history.redo(&mut doc).unwrap();
    assert_eq!(doc, done);

    let mut doc = start();
    let mut history = History::new(&doc);
    for mm in [Some(100.0), Some(200.0), None] {
        history
            .apply(&mut doc, set(1, mm), Some(GestureId(2)))
            .unwrap();
    }
    assert_eq!(history.undo_steps(), 0);
    assert_eq!(doc, start());
}

/// A drag of the height of a band is one undo step.
#[test]
fn a_drag_of_a_band_is_one_undo_step() {
    let set = |mm| Edit::SetBand {
        curve: CurveId(1),
        mm,
    };
    let mut doc = start();
    let mut history = History::new(&doc);
    for k in 0..=12_u32 {
        let mm = Some(20.0 + f64::from(k) * 5.0);
        history
            .apply(&mut doc, set(mm), Some(GestureId(1)))
            .unwrap();
    }
    history.close_gesture();
    assert_eq!((history.undo_steps(), history.undo_len()), (1, 1));
    assert_eq!(history.undo_label(), Some(EditLabel::SetBand));
    assert_eq!(doc.edges.bands().get(CurveId(1)), Some(80.0));
    history.undo(&mut doc).unwrap();
    assert_eq!(doc, start());
    history.redo(&mut doc).unwrap();
    assert_eq!(doc.edges.bands().get(CurveId(1)), Some(80.0));
}

/// The JSON of the fans: written only when there are some, read back, hostile values refused
/// without a panic.
#[test]
fn hem_fans_in_json() {
    assert!(!bits(&start()).contains("fans"));

    let mut doc = start();
    for (curve, deg) in [(2, 90.0), (0, MAX_FAN_DEG)] {
        doc.apply(&Edit::SetHemFan {
            curve: CurveId(curve),
            deg: Some(deg),
        })
        .unwrap()
        .unwrap();
    }
    let json = bits(&doc);
    assert!(
        json.contains(r#""edges":{"fans":[{"curve":0,"deg":360.0},{"curve":2,"deg":90.0}]}"#),
        "{json}"
    );
    assert_eq!(read(&json).unwrap(), doc);

    let hostile = [
        json.replace(r#""deg":90.0"#, r#""deg":0.0"#),
        json.replace(r#""deg":90.0"#, r#""deg":-0.0"#),
        json.replace(r#""deg":90.0"#, r#""deg":-90.0"#),
        json.replace(r#""deg":90.0"#, r#""deg":360.00001"#),
        json.replace(r#""deg":90.0"#, r#""deg":1e309"#),
        json.replace(r#""deg":90.0"#, r#""deg":null"#),
        json.replace(r#""deg":90.0"#, r#""deg":"90""#),
        json.replace(r#""deg":90.0"#, r#""deg":90.0,"piece":0"#),
        json.replace(r#","deg":90.0"#, ""),
        // Out of order, twice the same line.
        json.replace(
            r#"{"curve":0,"deg":360.0},{"curve":2,"deg":90.0}"#,
            r#"{"curve":2,"deg":90.0},{"curve":0,"deg":360.0}"#,
        ),
        json.replace(r#""curve":0,"deg":360.0"#, r#""curve":2,"deg":360.0"#),
        // A centre, an id beyond the lines.
        json.replace(r#""curve":2,"deg""#, r#""curve":4294967293,"deg""#),
        json.replace(r#""curve":2,"deg""#, r#""curve":4294967294,"deg""#),
        json.replace(r#""curve":2,"deg""#, r#""curve":4294967295,"deg""#),
        json.replace(r#""fans":["#, r#""fans":{"#),
        json.replace(r#""fans":"#, r#""fan":"#),
    ];
    for bad in &hostile {
        assert_ne!(bad, &json, "the case must change the JSON");
        assert!(read(bad).is_err(), "{bad}");
    }
}

fn read(json: &str) -> Result<Document, serde_json::Error> {
    serde_json::from_str(json)
}

/// The JSON of the settings: written only when there are some (the documents of before keep
/// their bytes), read back, and hostile values refused without a panic.
#[test]
fn spreads_and_gathered_edges_in_json() {
    let plain = start();
    let json = bits(&plain);
    assert!(
        !json.contains("spreads") && !json.contains("gathered"),
        "{json}"
    );

    let mut doc = start();
    for edit in [
        Edit::SetEdgeSpread {
            edge: edge_key(2, 1),
            ratio: Some(1.5),
        },
        Edit::SetEdgeSpread {
            edge: edge_key(0, 3),
            ratio: Some(MAX_SPREAD),
        },
        Edit::SetEdgeGathered {
            edge: edge_key(1, 0),
            on: true,
        },
    ] {
        doc.apply(&edit).unwrap().unwrap();
    }
    let json = bits(&doc);
    assert!(
        json.contains(
            r#""spreads":[{"piece":0,"curve":3,"ratio":6.0},{"piece":2,"curve":1,"ratio":1.5}],"gathered":[{"piece":1,"curve":0}]"#
        ),
        "{json}"
    );
    assert_eq!(read(&json).unwrap(), doc);
    // A ratio of 1 in a file is no setting.
    let one = json.replace(r#""ratio":1.5"#, r#""ratio":1.0"#);
    assert_eq!(read(&one).unwrap().edges.spread(edge_key(2, 1)), 1.0);
    assert!(read(&one).unwrap().edges.check_invariants().is_ok());

    let hostile = [
        json.replace(r#""ratio":1.5"#, r#""ratio":0.5"#),
        json.replace(r#""ratio":1.5"#, r#""ratio":-1.5"#),
        json.replace(r#""ratio":1.5"#, r#""ratio":6.000001"#),
        json.replace(r#""ratio":1.5"#, r#""ratio":1e309"#),
        json.replace(r#""ratio":1.5"#, r#""ratio":null"#),
        json.replace(r#""ratio":1.5"#, r#""ratio":"2""#),
        json.replace(r#""ratio":1.5"#, r#""ratio":1.5,"extra":0"#),
        json.replace(r#","ratio":1.5"#, ""),
        // Out of order, twice the same edge.
        json.replace(
            r#"{"piece":0,"curve":3,"ratio":6.0},{"piece":2,"curve":1,"ratio":1.5}"#,
            r#"{"piece":2,"curve":1,"ratio":1.5},{"piece":0,"curve":3,"ratio":6.0}"#,
        ),
        json.replace(r#""piece":0,"curve":3"#, r#""piece":2,"curve":1"#),
        // A centre, an id beyond the lines and the pieces.
        json.replace(r#""piece":0,"curve":3"#, r#""piece":0,"curve":4294967293"#),
        json.replace(r#""piece":0,"curve":3"#, r#""piece":0,"curve":4294967295"#),
        json.replace(r#""piece":0,"curve":3"#, r#""piece":4294967295,"curve":3"#),
        json.replace(
            r#""gathered":[{"piece":1,"curve":0}]"#,
            r#""gathered":[{"piece":1,"curve":0},{"piece":1,"curve":0}]"#,
        ),
        json.replace(
            r#""gathered":[{"piece":1,"curve":0}]"#,
            r#""gathered":[{"piece":1,"curve":4294967294}]"#,
        ),
        json.replace(
            r#""gathered":[{"piece":1,"curve":0}]"#,
            r#""gathered":[{"piece":1}]"#,
        ),
        json.replace(
            r#""gathered":[{"piece":1,"curve":0}]"#,
            r#""gathered":[{"piece":1,"curve":0,"on":true}]"#,
        ),
        json.replace(
            r#""gathered":[{"piece":1,"curve":0}]"#,
            r#""gathered":true"#,
        ),
        json.replace(r#""spreads":["#, r#""spreads":{"#),
    ];
    for bad in &hostile {
        assert_ne!(bad, &json, "the case must change the JSON");
        assert!(read(bad).is_err(), "{bad}");
    }
}
