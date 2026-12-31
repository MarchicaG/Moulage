//! "Can it be put on?" on the table (M8-T05): what `PatternView::entry` says is what the check
//! says of the garment as it is, for every reference garment; after any run of edits it is what
//! a new engine says of the same document; and `closed_around` is the "no" of a garment that
//! opens nowhere. The verdicts themselves are in `entry_golden.rs` and `entry_rules.rs`.

#[allow(dead_code)]
#[path = "common/entry_garment.rs"]
mod entry_garment;
#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use std::path::Path;

use entry_garment::EntryGarment;
use mou_core::scene::entry::{Entry, Place, Silence, Verdict};
use mou_core::{
    CentreKind, Closure, ClosureFrom, ClosureKind, Command, CurveId, EdgeKey, Edit, Engine,
    EntryView, EntryWay, FabricPreset, GestureId, Mode, PieceId, UiUpdate,
};
use proptest::prelude::*;
use sim_garment::garment;

fn json(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    std::fs::read_to_string(path).expect("a garment")
}

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn edit(engine: &mut Engine, edit: Edit) {
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    settle(engine);
}

fn said(engine: &Engine) -> (Entry, EntryView) {
    let pattern = &engine.scene().pattern;
    (
        *pattern.entry().expect("an answer"),
        pattern.view().entry.clone().expect("a view"),
    )
}

/// The table says what the check says of the garment read again from the engine.
fn assert_as_checked(engine: &Engine, what: &str) {
    let read = EntryGarment::of(engine);
    let mut expected = read.check(&read.worn(engine));
    let found = said(engine).0;
    // The helper divides the lengths of a gathered edge, the table has its ratio: the last bit.
    assert!(
        (found.have_mm - expected.have_mm).abs() < 1e-6,
        "{what}: {found:?} {expected:?}"
    );
    expected.have_mm = found.have_mm;
    assert_eq!(found, expected, "{what}");
}

/// The table says what a new engine says of the same document.
fn assert_as_new(engine: &Engine, what: &str) {
    let json = serde_json::to_string(engine.document()).expect("a document serializes");
    let mut fresh = Engine::new();
    fresh.submit(Command::LoadDocument { json });
    fresh.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut fresh);
    let (a, b) = (&engine.scene().pattern, &fresh.scene().pattern);
    assert_eq!(a.entry(), b.entry(), "{what}");
    assert_eq!(a.view().entry, b.view().entry, "{what}: the view");
    assert_eq!(a.closed_around(), b.closed_around(), "{what}");
}

#[test]
fn the_table_says_what_the_check_says() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("the garments")
        .flatten()
        .filter(|d| d.path().join("project.json").exists())
        .map(|d| d.file_name().into_string().expect("a name"))
        .collect();
    names.sort();
    assert_eq!(names.len(), 21, "{names:?}");
    for name in &names {
        for size in [38, 44, 54] {
            let engine = garment(&json(name), size);
            let what = format!("{name} {size}");
            assert_as_checked(&engine, &what);
            let (entry, view) = said(&engine);
            assert_eq!(view.verdict, entry.verdict, "{what}");
            // The border to light up is on edges that are on the table.
            assert_eq!(view.ring.is_empty(), entry.ring.is_none(), "{what}");
            for e in &view.ring {
                let pieces = &engine.scene().pattern.view().pieces;
                let piece = pieces.iter().find(|p| p.id == e.piece).expect("a piece");
                assert!((e.edge as usize) < piece.edges.len(), "{what}: {e:?}");
            }
            assert!(!engine.scene().pattern.closed_around(), "{what}");
        }
    }
}

/// The guided skirt with the back on the fold: "no", closed all round, and the seam to open; the
/// view crosses the bridge whole. With the zip proposed it is no longer closed.
#[test]
fn a_skirt_closed_all_round() {
    let mut engine = garment(&json("gonna-guidata"), 44);
    let pieces: Vec<PieceId> = engine.scene().pattern.seam_pieces().collect();
    for piece in pieces {
        let edge = EdgeKey {
            piece,
            curve: CurveId::CENTRE_BACK,
        };
        let kind = Some(CentreKind::Fold);
        edit(&mut engine, Edit::SetEdgeCentre { edge, kind });
    }
    engine.mark_all_dirty();
    engine.process();
    let update = engine.write_update_json().expect("an update").to_owned();
    let update: UiUpdate = serde_json::from_str(&update).expect("an update");
    let table = update.pattern.expect("the table");
    let entry = table.entry.expect("an answer");
    assert_eq!(entry, said(&engine).1, "the bridge");
    assert!(table.closed_around);
    assert_eq!(
        (entry.verdict, entry.way, entry.at),
        (Verdict::No, Some(EntryWay::Feet), Some(Place::Waist))
    );
    assert!(entry.need_mm > entry.have_mm && !entry.ring.is_empty());
    let remedy = entry.remedy.expect("a seam to open");
    assert!(table.seams.iter().any(|s| s.label == remedy.label));
    for part in &remedy.parts {
        let closure = Some(Closure {
            from: part.from,
            mm: part.mm,
            kind: ClosureKind::Zip,
        });
        let curve = part.curve;
        edit(&mut engine, Edit::SetClosure { curve, closure });
    }
    assert_eq!(said(&engine).0.verdict, Verdict::Yes);
    assert!(!engine.scene().pattern.closed_around());
    assert_as_new(&engine, "with its zip");
}

/// Nothing on the table, nothing said; half a garment, the silence and its reason.
#[test]
fn an_empty_table_and_half_a_garment() {
    let mut engine = Engine::new();
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    assert_eq!(engine.scene().pattern.view().entry, None);
    let engine = garment(&json("gonna"), 44);
    let view = said(&engine).1;
    assert_eq!(view.verdict, Verdict::Unknown);
    assert_eq!(view.silence, Some(Silence::Shape));
    assert_eq!((view.way, view.at, view.remedy), (None, None, None));
}

#[derive(Clone, Debug)]
enum Step {
    Size(u32),
    Ease(f32),
    Fabric(bool),
    Zip(u32, Option<f64>),
    Centre(bool, CentreKind),
    Drop(u32, f64),
    Mirror(bool),
    Undo,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        (19u32..=27).prop_map(|k| Step::Size(2 * k)),
        (0u8..=20).prop_map(|mm| Step::Ease(f32::from(mm))),
        any::<bool>().prop_map(Step::Fabric),
        (any::<u32>(), proptest::option::of(1u32..60))
            .prop_map(|(k, mm)| Step::Zip(k, mm.map(|mm| f64::from(mm) * 10.0))),
        (any::<bool>(), 0u8..3).prop_map(|(back, k)| {
            let kind = [CentreKind::Fold, CentreKind::Seam, CentreKind::Open][usize::from(k)];
            Step::Centre(back, kind)
        }),
        (any::<u32>(), 0u8..20).prop_map(|(k, mm)| Step::Drop(k, f64::from(mm) * 10.0)),
        any::<bool>().prop_map(Step::Mirror),
        Just(Step::Undo),
    ]
}

/// Edits the document refuses (a zip where none can go, a centre without the mirror) are part
/// of the walk: they must change nothing.
fn take(engine: &mut Engine, step: &Step) {
    let curves: Vec<CurveId> = engine.document().lines.curves().map(|c| c.id).collect();
    // The undo may have taken the garment away: then no line has this id, and it is refused.
    let curve = |k: u32| match curves.len() {
        0 => CurveId(k),
        n => curves[k as usize % n],
    };
    match *step {
        Step::Size(size) => {
            engine.submit(Command::ApplySize {
                size,
                gesture: GestureId(7),
            });
            engine.submit(Command::EndGesture {
                gesture: GestureId(7),
            });
        }
        Step::Undo => engine.submit(Command::Undo {}),
        Step::Ease(mm) => edit(engine, Edit::SetEase { mm }),
        Step::Mirror(on) => edit(engine, Edit::SetSymmetry { on }),
        Step::Fabric(knit) => {
            let fabric = if knit {
                FabricPreset::Jersey
            } else {
                FabricPreset::Tela
            };
            edit(engine, Edit::SetFabric { fabric });
        }
        Step::Zip(k, mm) => {
            let closure = Some(Closure {
                from: ClosureFrom::Start,
                mm,
                kind: ClosureKind::Zip,
            });
            let curve = curve(k);
            edit(engine, Edit::SetClosure { curve, closure });
        }
        Step::Centre(back, kind) => {
            let curve = if back {
                CurveId::CENTRE_BACK
            } else {
                CurveId::CENTRE_FRONT
            };
            let pieces: Vec<PieceId> = engine.document().pieces.ids().to_vec();
            for piece in pieces {
                let edge = EdgeKey { piece, curve };
                let kind = Some(kind);
                edit(engine, Edit::SetEdgeCentre { edge, kind });
            }
        }
        Step::Drop(k, mm) => {
            let curve = curve(k);
            edit(engine, Edit::SetCurveDrop { curve, mm });
        }
    }
    settle(engine);
}

/// 24, or `PROPTEST_CASES`.
fn cases() -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(24)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(), ..ProptestConfig::default() })]

    #[test]
    fn after_any_edits_it_is_what_a_new_engine_says(
        name in prop::sample::select(vec![
            "abito", "abito-monospalla", "gonna-guidata", "gonna-ruota", "pantaloni", "corpetto-manica",
        ]),
        steps in prop::collection::vec(step(), 1..5),
    ) {
        let mut engine = garment(&json(name), 44);
        for step in &steps {
            take(&mut engine, step);
            assert_as_new(&engine, &format!("{name} {steps:?} at {step:?}"));
        }
    }
}
