//! Seven test garments that are not the golden ones (M3-T07, review of M2 case 2): built with
//! the edits of the engine from the points and the reference lines of the body, as the recipe
//! of the golden garments does, or opened from the documents of `tests/data/`, which were
//! built the same way.
//!
//! Shared by path (`#[path = "common/garments.rs"] mod garments;`) by tests that also declare
//! `mod lines;` (`common/lines.rs`) and `mod make_golden;` (`examples/make_golden.rs`) at their
//! root.

use glam::Vec3A;
use mou_core::{
    Anchor, Command, Copies, CurveId, CurveKind, Edit, EditLabel, Engine, LandmarkKey, Mode,
    NodeId, PieceId, RefLineKey,
};
use mou_math::Ray;

use crate::lines;
use crate::make_golden::{Garment, apply_size, build, engine_at_golden_size};

/// The sizes every garment is checked at.
pub const SIZES: [u32; 3] = [38, 44, 54];

/// A garment of the test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A skirt in four gores: closed waist and hem, four lines between them.
    FourGores,
    /// The bodice of the recipe without darts, cut by a princess line in front and behind.
    Princess,
    /// The bodice of the recipe with its front waist dart drawn as a V.
    VWaist,
    /// A bodice with its waist dart drawn as a V on the (lengthened) hem (`v_bodice.json`).
    VHem,
    /// The bodice of N2: a wide V at the waist, at the limit of the rule of the V
    /// (`v_waist_bodice_54.json`).
    VWide,
    /// A skirt in one piece, sewn to itself along one line.
    Tube,
    /// A bodice over a skirt in gores, the gores pieces: a seam at the waist between pieces.
    BodiceOverGores,
}

impl Kind {
    pub const ALL: [Self; 7] = [
        Self::FourGores,
        Self::Princess,
        Self::VWaist,
        Self::VHem,
        Self::VWide,
        Self::Tube,
        Self::BodiceOverGores,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::FourGores => "four gores",
            Self::Princess => "princess bodice",
            Self::VWaist => "V at the waist",
            Self::VHem => "V on the hem",
            Self::VWide => "wide V (N2)",
            Self::Tube => "tube skirt",
            Self::BodiceOverGores => "bodice over gores",
        }
    }
}

const V_BODICE: &str = include_str!("../data/v_bodice.json");
const V_WAIST_BODICE_54: &str = include_str!("../data/v_waist_bodice_54.json");
const BODICE_OVER_GORES: &str = include_str!("../data/bodice_over_gores.json");

/// Seeds of the two gores of `bodice_over_gores.json`, below its waist: the centre and the
/// side one.
const GORE_SEEDS: [Anchor; 2] = [
    Anchor {
        face: 21535,
        u: 0.326_929_33,
        v: 0.266_546_88,
    },
    Anchor {
        face: 21469,
        u: 0.056_583_248,
        v: 0.921_556_7,
    },
];

fn apply(engine: &mut Engine, edit: Edit, label: EditLabel) {
    engine
        .apply_line_edit(edit, None, label)
        .unwrap_or_else(|reason| panic!("a valid edit: {reason:?}"));
}

fn curve(engine: &mut Engine, kind: CurveKind, nodes: Vec<NodeId>) -> CurveId {
    let id = engine.new_curve_id().expect("ids left");
    apply(
        engine,
        Edit::AddCurve { id, kind, nodes },
        EditLabel::DrawLine,
    );
    id
}

/// A piece with its seed, a name, cut as a mirrored pair if `pair`.
fn piece(engine: &mut Engine, name: &str, seed: Anchor, pair: bool) -> PieceId {
    let id = engine.new_piece_id().expect("ids left");
    let edit = Edit::AddPiece {
        id,
        seed,
        name: Box::default(),
    };
    apply(engine, edit, EditLabel::AddPiece);
    let edit = Edit::SetPieceName {
        id,
        name: name.to_owned(),
    };
    apply(engine, edit, EditLabel::RenamePiece);
    if pair {
        let copies = Copies::MirroredPair;
        apply(
            engine,
            Edit::SetPieceCopies { id, copies },
            EditLabel::SetCopies,
        );
    }
    id
}

fn position(engine: &Engine, at: Anchor) -> Vec3A {
    let body = &engine.scene().body;
    let surface = body.surface();
    body.surface_point(at)
        .expect("an anchor of the body")
        .position(surface.topo, surface.pos)
}

/// The point of the body hit by a horizontal ray at `x`, height `y`, from the front or the
/// back.
fn seed(engine: &Engine, x: f32, y: f32, front: bool) -> Anchor {
    let z = if front { 1.0 } else { -1.0 };
    let ray = Ray::new(Vec3A::new(x, y, 1000.0 * z), Vec3A::new(0.0, 0.0, -z));
    let hit = engine
        .scene()
        .body
        .raycast(&ray, f32::INFINITY)
        .expect("the ray hits the body");
    mou_core::scene::anchor(hit.point)
}

fn nodes_of(engine: &Engine, id: CurveId) -> Vec<NodeId> {
    engine
        .document()
        .lines
        .curve(id)
        .expect("a curve")
        .nodes
        .to_vec()
}

fn load(json: &str) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    engine.process();
    assert!(!engine.document().lines.is_empty(), "a document");
    engine
}

/// A skirt in four gores: the waist and the hem ring (at the height of the hip line) through
/// eight nodes each, and four taut lines between them at the front, the sides and the back.
fn four_gores() -> (Engine, CurveId) {
    let mut engine = engine_at_golden_size();
    let waist_y = lines::line_height(&engine, RefLineKey::Waist);
    let hem_y = lines::line_height(&engine, RefLineKey::Hips);
    let angles = [0.0_f32, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0];
    let mut rings = Vec::new();
    for y in [waist_y, hem_y] {
        let nodes: Vec<NodeId> = angles
            .iter()
            .map(|&a| {
                let at = lines::torso_point(&engine, y, a);
                lines::add_node(&mut engine, at)
            })
            .collect();
        rings.push(nodes);
    }
    let mut closed = [CurveId(0); 2];
    for (k, nodes) in rings.iter().enumerate() {
        let mut ring = nodes.clone();
        ring.push(ring[0]);
        closed[k] = curve(&mut engine, CurveKind::Spline, ring);
    }
    for k in (0..8).step_by(2) {
        curve(
            &mut engine,
            CurveKind::Geodesic,
            vec![rings[0][k], rings[1][k]],
        );
    }
    let mid = f32::midpoint(waist_y, hem_y);
    for (k, name) in ["Davanti", "Lato sinistro", "Dietro", "Lato destro"]
        .into_iter()
        .enumerate()
    {
        #[allow(clippy::cast_precision_loss)]
        let angle = 45.0 + 90.0 * k as f32;
        let at = lines::torso_point(&engine, mid, angle);
        piece(&mut engine, name, at, false);
    }
    engine.update_graph();
    (engine, closed[1])
}

/// The bodice of the recipe with the darts taken away and, in their place, a princess line in
/// front (shoulder, bust point, waist) and one behind (shoulder, blade, waist): four pieces.
fn princess() -> (Engine, CurveId) {
    let mut engine = engine_at_golden_size();
    build(&mut engine, Garment::Bodice);
    let ids = engine.document().lines.curve_ids().to_vec();
    // The lines of the recipe: neckline, shoulder, armhole, side, waist, centres, then the
    // darts: front waist, side, back waist, shoulder.
    let front_dart = nodes_of(&engine, ids[7]);
    let side_dart = nodes_of(&engine, ids[8]);
    let back_dart = nodes_of(&engine, ids[9]);
    let shoulder_dart = nodes_of(&engine, ids[10]);
    for &id in &ids[7..=10] {
        apply(&mut engine, Edit::RemoveCurve { id }, EditLabel::DeleteLine);
    }
    for id in [front_dart[1], side_dart[1], back_dart[1]] {
        apply(&mut engine, Edit::RemoveNode { id }, EditLabel::DeleteNode);
    }
    let apex = lines::landmark(&engine, LandmarkKey::BustApexL);
    let apex = lines::add_node(&mut engine, apex);
    curve(
        &mut engine,
        CurveKind::Spline,
        vec![shoulder_dart[0], apex, front_dart[0]],
    );
    curve(
        &mut engine,
        CurveKind::Spline,
        vec![shoulder_dart[0], shoulder_dart[1], back_dart[0]],
    );
    // Side panels: between the princess lines and the side seam, below the bust.
    let y = position(&engine, lines::landmark(&engine, LandmarkKey::BustApexL)).y - 90.0;
    let front = lines::torso_point(&engine, y, 70.0);
    let back = lines::torso_point(&engine, y, 110.0);
    piece(&mut engine, "Fianco davanti", front, true);
    piece(&mut engine, "Fianco dietro", back, true);
    engine.update_graph();
    (engine, ids[4])
}

/// The bodice of the recipe with its front waist dart drawn as a V: two taut lines from the
/// nodes on either side of the foot of the dart to the tip of the dart.
fn v_waist() -> (Engine, CurveId) {
    let mut engine = engine_at_golden_size();
    build(&mut engine, Garment::Bodice);
    let ids = engine.document().lines.curve_ids().to_vec();
    let (waist, dart) = (ids[4], ids[7]);
    let (foot, tip) = {
        let n = nodes_of(&engine, dart);
        (n[0], n[1])
    };
    let on_waist = nodes_of(&engine, waist);
    let at = on_waist
        .iter()
        .position(|&n| n == foot)
        .expect("the foot is on the waist");
    let (a, b) = (on_waist[at - 1], on_waist[at + 1]);
    apply(
        &mut engine,
        Edit::RemoveCurve { id: dart },
        EditLabel::DeleteLine,
    );
    let mut without = on_waist;
    without.remove(at);
    apply(
        &mut engine,
        Edit::SetCurveNodes {
            id: waist,
            nodes: without,
        },
        EditLabel::BendLine,
    );
    apply(
        &mut engine,
        Edit::RemoveNode { id: foot },
        EditLabel::DeleteNode,
    );
    curve(&mut engine, CurveKind::Geodesic, vec![a, tip]);
    curve(&mut engine, CurveKind::Geodesic, vec![b, tip]);
    engine.update_graph();
    (engine, waist)
}

/// A skirt in one piece, all the way round between the waist and the hip line, opened by one
/// line down the left side.
fn tube() -> (Engine, CurveId) {
    let mut engine = engine_at_golden_size();
    let (_, waist) = lines::girth(&mut engine, RefLineKey::Waist, 12);
    let (hem, hips) = lines::girth(&mut engine, RefLineKey::Hips, 12);
    let side_x = |engine: &Engine, nodes: &[NodeId]| {
        *nodes[..nodes.len() - 1]
            .iter()
            .max_by(|a, b| {
                let x = |id: &NodeId| {
                    position(engine, engine.document().lines.node(*id).expect("a node")).x
                };
                x(a).total_cmp(&x(b))
            })
            .expect("nodes")
    };
    let (top, bottom) = (side_x(&engine, &waist), side_x(&engine, &hips));
    curve(&mut engine, CurveKind::Geodesic, vec![top, bottom]);
    let seed = lines::torso_point(&engine, 930.0, 0.0);
    piece(&mut engine, "Gonna", seed, false);
    engine.update_graph();
    (engine, hem)
}

/// The bodice over a skirt in gores of `bodice_over_gores.json`, with the two gores made
/// pieces: the bodice and the gores are sewn at the waist. The line whose hem is lengthened
/// by [`engine`] is the waist of the bodice.
fn bodice_over_gores() -> (Engine, CurveId) {
    let mut engine = load(BODICE_OVER_GORES);
    for (name, at) in ["Telo centrale", "Telo laterale"]
        .into_iter()
        .zip(GORE_SEEDS)
    {
        piece(&mut engine, name, at, true);
    }
    engine.update_graph();
    (engine, CurveId(4))
}

/// How far the hem of `kind` is lengthened in the variants with a longer hem, mm.
pub const fn longer_hem_mm(kind: Kind) -> f64 {
    match kind {
        Kind::FourGores | Kind::Tube => 350.0,
        Kind::Princess | Kind::VWaist => 100.0,
        Kind::VHem => 160.0,
        Kind::VWide => 80.0,
        Kind::BodiceOverGores => 120.0,
    }
}

/// `kind` as it is built, on the body of size 44 (its document's own size for those opened
/// from a file) with the margins of its document, and the line whose hem is lengthened in the
/// variants with a longer one.
pub fn built(kind: Kind) -> (Engine, CurveId) {
    match kind {
        Kind::FourGores => four_gores(),
        Kind::Princess => princess(),
        Kind::VWaist => v_waist(),
        Kind::VHem => (load(V_BODICE), CurveId(4)),
        Kind::VWide => (load(V_WAIST_BODICE_54), CurveId(4)),
        Kind::Tube => tube(),
        Kind::BodiceOverGores => bodice_over_gores(),
    }
}

/// `kind` on the body of `size`, in the pattern mode, settled; with the hem lengthened by
/// [`longer_hem_mm`] if `longer`.
pub fn engine(kind: Kind, size: u32, longer: bool) -> Engine {
    let (mut engine, hem) = built(kind);
    if longer {
        apply(
            &mut engine,
            Edit::SetCurveDrop {
                curve: hem,
                mm: longer_hem_mm(kind),
            },
            EditLabel::SetHemDrop,
        );
    }
    apply_size(&mut engine, size, 50);
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

/// Frames until no curve is stale and no piece waits for its flattening, then one more.
pub fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
}

/// The document of `kind` as JSON, on the body of size 44, to start from.
pub fn document_json(kind: Kind, longer: bool) -> String {
    let engine = engine(kind, 44, longer);
    serde_json::to_string(engine.document()).expect("a document serializes")
}

// The sleeve of the probe (M3-T19) and of the golden `corpetto-manica` (M3-T35): its recipe
// moved to `examples/make_golden.rs`, which writes the golden file from it.
#[allow(unused_imports)]
pub use crate::make_golden::{
    Sleeve, SleeveRecipe, arm_along, arm_point, arm_section, sleeve, sleeve_folded,
};
