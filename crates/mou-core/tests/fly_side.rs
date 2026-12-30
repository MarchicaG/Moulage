//! Which front the fly lies over (M8, `docs/plans/M8-patta.md`, T3), and where the zip stops: with
//! everything on the garment, and where the centre is not straight.

#[path = "common/fly.rs"]
#[allow(dead_code)]
mod fly;

use fly::{SIZES, band, close, load, settle, view};
use mou_core::scene::fly::OVER_IS_WEARERS_RIGHT;
use mou_core::{
    ClosureKind, ClosureNote, Command, CurveId, Engine, ExtraKind, GestureId, Mode, PieceId,
};

/// Where the seed of piece `id` is on the body, across it, mm: +x is the left of the wearer.
fn across(engine: &Engine, id: PieceId) -> f32 {
    let seed = engine.document().pieces.get(id).expect("a piece").seed;
    let body = &engine.scene().body;
    let surface = body.surface();
    let at = body.surface_point(seed).expect("on the body");
    at.position(surface.topo, surface.pos).x
}

/// The front that lies over is on the right of the wearer, at -x: the one drawn, or its copy.
#[test]
fn the_right_of_the_wearer_lies_over() {
    for size in [38, 44, 54] {
        let mut engine = load("pantaloni", size);
        close(&mut engine, ClosureKind::Fly, 160.0);
        let own = &engine.scene().pattern.flies().flies()[0];
        assert_eq!(own.problem, None, "{size}");
        let x = across(&engine, view(&engine).flies[0].piece);
        assert!(x.abs() > 10.0, "{size}: {x}");
        let over = if own.over_is_copy { -x } else { x };
        assert_eq!(over < 0.0, OVER_IS_WEARERS_RIGHT, "{size}: {x}");
    }
}

/// The straight skirt without its side seam, on the fold at the back: one piece, cut once, sewn to
/// itself at the centre front.
fn skirt_in_one_piece() -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/gonna-piega/project.json");
    let json = std::fs::read_to_string(path).expect("a golden garment");
    let mut doc: serde_json::Value = serde_json::from_str(&json).expect("a document");
    let without = |list: &mut serde_json::Value, key: &str, id: u32| {
        let list = list.as_array_mut().expect("a list");
        list.retain(|v| v[key] != id);
    };
    without(&mut doc["lines"]["curves"], "id", 4);
    without(&mut doc["pieces"], "id", 1);
    without(&mut doc["edges"]["allowances"], "piece", 1);
    doc["mirrored"] = serde_json::json!([]);
    doc["edges"]["centres"] = serde_json::json!([
        { "piece": 0, "curve": CurveId::CENTRE_FRONT.0, "kind": "seam" },
        { "piece": 0, "curve": CurveId::CENTRE_BACK.0, "kind": "fold" },
    ]);
    // The nodes of the side seam alone.
    let used: Vec<serde_json::Value> = (doc["lines"]["curves"].as_array().expect("curves"))
        .iter()
        .flat_map(|c| c["nodes"].as_array().expect("nodes").clone())
        .collect();
    let nodes = doc["lines"]["nodes"].as_array_mut().expect("nodes");
    nodes.retain(|n| used.contains(&n["id"]));
    let mut engine = Engine::new();
    let json = doc.to_string();
    engine.submit(Command::LoadDocument { json });
    let mode = Mode::Pattern;
    engine.submit(Command::SetMode { mode });
    settle(&mut engine);
    engine
}

/// One piece has both sides of the centre: the fly is on it as on two.
#[test]
fn a_skirt_in_one_piece_has_its_fly() {
    let mut engine = skirt_in_one_piece();
    close(&mut engine, ClosureKind::Fly, 160.0);
    let pattern = &engine.scene().pattern;
    assert_eq!(pattern.seam_pieces().count(), 1);
    assert_eq!(pattern.closures().closures[0].problem, None);
    let own = &pattern.flies().flies()[0];
    assert_eq!(own.problem, None);
    let x = across(&engine, view(&engine).flies[0].piece);
    assert_eq!((x > 0.0) == OVER_IS_WEARERS_RIGHT, own.over_is_copy, "{x}");
    let kinds: Vec<_> = view(&engine).extras.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [ExtraKind::FlyFacing, ExtraKind::FlyShield]);
}

/// Where the centre bends the zip stops before, in whole centimetres, and says so; the document
/// keeps what was asked. The facing, the shield and the stitching are as long as it.
#[test]
fn a_zip_too_long_for_a_straight_centre_is_shortened() {
    let mut moved = 0;
    for size in SIZES {
        let mut engine = load("pantaloni", size);
        close(&mut engine, ClosureKind::Fly, 200.0);
        let pattern = &engine.scene().pattern;
        let own = &pattern.closures().closures[0];
        assert_eq!((own.problem, own.asked.mm), (None, Some(200.0)), "{size}");
        let long = own.total_mm;
        assert!((160.0..=200.5).contains(&long), "{size}: {long}");
        if long < 199.0 {
            assert_eq!(own.note, Some(ClosureNote::Moved), "{size}");
            assert!((long / 10.0 - (long / 10.0).round()).abs() < 0.1, "{long}");
            moved += 1;
        }
        let set = pattern.flies();
        assert_eq!(set.flies()[0].problem, None, "{size}");
        let facing = set.parts()[0].piece.edges[0].len_mm;
        let [a, b] = set.parts()[1].piece.bbox;
        assert!((facing - long).abs() < 0.5, "{size}: {facing} for {long}");
        assert!((b.y - a.y - long - 35.0).abs() < 0.6, "{size}");
    }
    assert!(moved > 0, "the largest sizes bend");
}

/// Pockets on both sides, the waistband and the fly: each has its letter, in the order of the
/// table.
#[test]
fn with_pockets_and_a_waistband() {
    let mut engine = load("pantaloni", 44);
    band(&mut engine);
    let (curve, on, gesture) = (CurveId(3), true, GestureId(4));
    engine.submit(Command::SetPocket { curve, on, gesture });
    settle(&mut engine);
    close(&mut engine, ClosureKind::Fly, 160.0);
    let shown = view(&engine);
    let kinds: Vec<_> = shown.extras.iter().map(|e| e.kind).collect();
    let at = |kind| kinds.iter().position(|&k| k == kind).expect("there");
    let facing = at(ExtraKind::FlyFacing);
    assert_eq!(at(ExtraKind::FlyShield), facing + 1);
    assert!(facing >= 2, "after the bags: {kinds:?}");
    assert!(facing + 2 < kinds.len(), "before the waistband: {kinds:?}");
    let label = shown.extras[facing].label;
    assert_eq!(label, shown.flies[0].label);
    let bags = &shown.extras[..facing];
    assert!(bags.iter().all(|e| e.label < label), "{label}");
    assert!(shown.extras[facing + 2..].iter().all(|e| e.label != label));
}
