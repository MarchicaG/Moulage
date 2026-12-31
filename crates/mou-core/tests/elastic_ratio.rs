//! How much a border opens for its elastic (M11, `docs/plans/M11-elastico.md`), size by size: what
//! lets the widest of the trunk through and 40 mm, never in the file.

#[path = "common/elastic.rs"]
mod elastic;
#[path = "common/fly.rs"]
#[allow(dead_code)]
mod fly;

use elastic::{BACK, closed, elastic, put, shown};
use fly::{SIZES, WAIST, settle, view};
use mou_core::scene::entry::Verdict;
use mou_core::{
    Closure, ClosureFrom, ClosureKind, Command, EdgeKey, Edit, Engine, EntryWay, ExtraKind,
    GestureId, PatternEdgeView, PieceId,
};

/// The widest of the body under the waist, below the line of the hips, and 40 mm, at each of [`SIZES`].
const RING: [f64; 9] = [
    931.0, 971.0, 1014.0, 1056.0, 1098.0, 1161.0, 1202.0, 1242.0, 1282.0,
];
/// Over the waist of the body, which is that of the skirt.
const RATIO: [f64; 9] = [
    1.551, 1.516, 1.489, 1.465, 1.443, 1.413, 1.395, 1.378, 1.363,
];
/// The elastic to buy, with its lap.
const CUT: [f64; 9] = [
    565.0, 600.0, 640.0, 675.0, 710.0, 765.0, 800.0, 835.0, 870.0,
];

fn waist(engine: &Engine) -> Vec<(PieceId, PatternEdgeView)> {
    let pieces = view(engine).pieces.iter();
    let edges = pieces.flat_map(|p| p.edges.iter().map(|e| (p.id, *e)));
    edges.filter(|(_, e)| e.curve == WAIST).collect()
}

/// The table, without what counts its changes.
fn table(engine: &Engine) -> (String, Vec<f32>) {
    let mut shown = view(engine).clone();
    shown.revision = 0;
    let json = serde_json::to_string(&shown).expect("a view");
    (json, engine.pattern_geometry().to_vec())
}

#[test]
fn the_waist_opens_for_the_hips_at_every_size() {
    let mut engine = closed("gonna-guidata", 44);
    elastic(&mut engine, WAIST, Some(25.0));
    let file = serde_json::to_string(&engine.document().edges).expect("JSON");
    for (k, size) in SIZES.into_iter().enumerate() {
        let gesture = GestureId(size);
        engine.submit(Command::ApplySize { size, gesture });
        settle(&mut engine);
        let own = shown(&engine);
        assert_eq!(own.problem, None, "{size}");
        assert!((own.ring_mm - RING[k]).abs() <= 1.0, "{size}: {own:?}");
        assert!((own.ratio - RATIO[k]).abs() <= 0.01, "{size}: {own:?}");
        assert!((own.ring_mm - own.stretch_mm - 40.0).abs() < 0.1, "{size}");
        assert!((own.cut_mm - CUT[k]).abs() < 1e-9, "{size}: {own:?}");
        // The casing is as long as what it is sewn to, a closed ring.
        let parts = view(&engine).extras.iter();
        let parts = parts.filter(|x| x.kind == ExtraKind::Casing);
        let casing: f64 = parts.map(|x| x.len_mm).sum();
        assert!((casing - own.ring_mm).abs() <= 0.5, "{size}: {casing}");
        let printed: f64 = waist(&engine).iter().map(|(_, e)| 2.0 * e.len_mm).sum();
        assert!((casing - printed).abs() <= 0.5, "{size}: {printed}");
        // Each piece is gathered back to what was traced.
        for (piece, e) in waist(&engine) {
            let gather = e.gather.expect("gathered by the elastic");
            assert!((gather.from_mm - e.len_mm).abs() < 1e-9, "{piece:?}");
            assert!((gather.from_mm / gather.to_mm - own.ratio).abs() < 1e-3);
        }
        // The seams are as long as they were on both sides.
        let sewn = view(&engine).seams.iter().map(|s| s.sewn_mm);
        assert!(sewn.clone().count() > 0);
        for [a, b] in sewn {
            assert!((a - b).abs() < 1.0, "{size}: {a} and {b}");
        }
        let entry = view(&engine).entry.clone().expect("a verdict");
        assert_eq!(
            (entry.verdict, entry.way),
            (Verdict::Yes, Some(EntryWay::Feet))
        );
        assert!(entry.have_mm - entry.need_mm >= 39.0, "{size}: {entry:?}");
    }
    let after = serde_json::to_string(&engine.document().edges).expect("JSON");
    assert_eq!(after, file, "nothing of it is in the document");
}

/// Held shut and with no elastic, nobody gets in: it is the elastic that opens the waist.
#[test]
fn without_it_the_closed_skirt_is_shut() {
    let mut engine = closed("gonna-guidata", 44);
    let (curve, kind) = (BACK, ClosureKind::Zip);
    let (from, mm) = (ClosureFrom::Start, Some(20.0));
    let closure = Some(Closure { from, mm, kind });
    put(&mut engine, Edit::SetClosure { curve, closure });
    let entry = view(&engine).entry.clone().expect("a verdict");
    assert_eq!(entry.verdict, Verdict::No);
}

/// What the user asks of an edge holds where it is more, piece by piece; less is not seen.
#[test]
fn a_wider_opening_of_the_user_holds() {
    let mut engine = closed("gonna-guidata", 44);
    elastic(&mut engine, WAIST, Some(25.0));
    let (least, before) = (shown(&engine), table(&engine));
    let curve = WAIST;
    let edge = |piece| EdgeKey { piece, curve };
    let of = |engine: &Engine, piece| {
        let all = waist(engine);
        all.iter().find(|(p, _)| *p == piece).expect("it").1.spread
    };
    let (one, other) = (PieceId(0), PieceId(1));
    let ratio = Some(1.2);
    let edit = |piece, ratio| Edit::SetEdgeSpread {
        edge: edge(piece),
        ratio,
    };
    put(&mut engine, edit(one, ratio));
    assert!((of(&engine, one) - least.ratio).abs() < 1e-3);
    put(&mut engine, edit(one, Some(1.8)));
    assert!((of(&engine, one) - 1.8).abs() < 1e-9);
    assert!((of(&engine, other) - least.ratio).abs() < 1e-3);
    let own = shown(&engine);
    assert_eq!(own.problem, None);
    assert!(own.ring_mm > least.ring_mm + 50.0);
    assert!((own.worn_mm - least.worn_mm).abs() < 1e-9);
    // Gathered or not makes no difference: the elastic does it.
    let wide = table(&engine);
    let on = true;
    put(
        &mut engine,
        Edit::SetEdgeGathered {
            edge: edge(one),
            on,
        },
    );
    let gathered = shown(&engine);
    assert_eq!(gathered.ring_mm.to_bits(), own.ring_mm.to_bits());
    assert_eq!(table(&engine).1, wide.1);
    for _ in 0..3 {
        engine.submit(Command::Undo {});
    }
    settle(&mut engine);
    assert_eq!(table(&engine), before);
}

/// Put, taken off and undone, whatever the way there the table is the same to the bit; and to update it
/// again changes nothing.
#[test]
fn the_table_does_not_remember_how_it_got_there() {
    for size in [38, 44, 54] {
        let mut engine = closed("gonna-ruota", size);
        let plain = table(&engine);
        elastic(&mut engine, WAIST, Some(25.0));
        let with = table(&engine);
        assert_ne!(with, plain);
        let cuts = engine.scene().pattern.cut_lines();
        engine.submit(Command::SelectCurve { id: WAIST });
        settle(&mut engine);
        assert_eq!(engine.scene().pattern.cut_lines(), cuts);
        elastic(&mut engine, WAIST, None);
        assert_eq!(table(&engine), plain, "{size}: taken off");
        engine.submit(Command::Undo {});
        settle(&mut engine);
        assert_eq!(table(&engine), with, "{size}: undone");
        engine.submit(Command::Undo {});
        settle(&mut engine);
        assert_eq!(table(&engine), plain, "{size}: undone again");
        // Opened from the file.
        engine.submit(Command::Redo {});
        settle(&mut engine);
        let mut other = Engine::new();
        let doc = engine.document().clone();
        let body = engine.body_stamp();
        let mut json = String::new();
        mou_core::file::write_project(&doc, body, &mut json);
        other.submit(Command::LoadDocument { json });
        other.submit(Command::SetMode {
            mode: mou_core::Mode::Pattern,
        });
        settle(&mut other);
        assert_eq!(table(&other).1, with.1, "{size}: from the file");
    }
}
