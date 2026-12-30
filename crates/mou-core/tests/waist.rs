//! Where the UI offers a waistband (M8-T18, `PatternView::waist`), and what it reads of one in
//! the lines mode, where the table is not looked at.

use mou_core::{Command, CurveId, Edit, Engine, GestureId, Mode, PatternEdgeKind, PatternView};

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn load(name: &str, size: u32) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(path).expect("a golden garment");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    settle(&mut engine);
    engine
}

fn view(engine: &Engine) -> &PatternView {
    engine.scene().pattern.view()
}

/// Of the thirteen garments only skirts and trousers have a border at the waist; a band takes
/// every line offered, at every size, and the line goes on being offered with the band on.
#[test]
fn the_waist_is_offered_where_a_band_holds() {
    for (name, offered) in [
        ("gonna-guidata", true),
        ("gonna-piega", true),
        ("gonna-ruota", true),
        ("pantaloni", true),
        ("abito", false),
        ("abito-lungo", false),
        ("abito-monospalla", false),
        ("corpetto", false),
        ("corpetto-manica", false),
        ("corpetto-manica-lunga", false),
        ("corpetto-piega", false),
        ("tuta", false),
        // Half a garment: the borders cannot be told.
        ("gonna", false),
    ] {
        for size in [38, 44, 54] {
            let mut engine = load(name, size);
            let waist = view(&engine).waist.clone();
            assert_eq!(!waist.is_empty(), offered, "{name} {size}: {waist:?}");
            for curve in waist.clone() {
                let edges = view(&engine).pieces.iter().flat_map(|p| &p.edges);
                let mut own = edges.filter(|e| e.curve == curve);
                assert!(
                    own.any(|e| e.kind == PatternEdgeKind::Free && !e.hem),
                    "{name} {size}: {curve:?}"
                );
                let edit = |mm| Command::Edit {
                    edit: Edit::SetBand { curve, mm },
                    gesture: None,
                };
                engine.submit(edit(Some(40.0)));
                settle(&mut engine);
                assert_eq!(view(&engine).bands[0].problem, None, "{name} {size}");
                assert_eq!(view(&engine).waist, waist, "{name} {size}");
                engine.submit(edit(None));
                settle(&mut engine);
            }
        }
    }
}

/// In the lines mode the waist selected keeps the table up to date, and so does a band by itself,
/// with nothing selected.
#[test]
fn in_the_lines_mode_the_band_is_kept_up_to_date() {
    let mut engine = load("pantaloni", 44);
    let curve: CurveId = view(&engine).waist[0];
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    let height = |engine: &Engine| view(engine).bands.first().map(|b| b.height_mm);
    for (g, mm) in [(10, Some(40.0)), (11, Some(65.0)), (12, None)] {
        engine.submit(Command::Edit {
            edit: Edit::SetBand { curve, mm },
            gesture: Some(GestureId(g)),
        });
        engine.submit(Command::EndGesture {
            gesture: GestureId(g),
        });
        settle(&mut engine);
        assert_eq!(engine.interaction().selection, None);
        // Without any band the table is not kept up to date: what it had is not shown.
        if mm.is_some() {
            assert_eq!(height(&engine), mm);
        }
    }
}
