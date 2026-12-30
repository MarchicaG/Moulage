//! The check of the nine sizes (M5-T08, D111, D112) and the fabric and the order of sewing of
//! the table (D113).
//!
//! - Each size of the check is what a new engine shows at that size: how it prints (the
//!   conditions of the print bar) and its worst seam, to the bit.
//! - The engine of the UI does not move while the sizes are checked, with a clock (slices) or
//!   without: its body, its table, its geometry and its guide stay as they are.
//! - The check is of the document: a size applied or one of its measurements moved keeps it;
//!   the ease, the lines, a measurement no size sets empty it; a check running when the
//!   document changes starts again, and only once the document stops changing.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use std::time::Instant;

use mou_core::{
    Command, Edit, Engine, FabricView, GestureId, Measurement, Mode, Paper, SewingStepKind,
    SizeCheck, SizeState, UiUpdate,
};

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

fn golden(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

/// The garment `name` at size 44 on the table, settled.
fn engine_with(name: &str) -> Engine {
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json: golden(name) });
    engine.submit(Command::ApplySize {
        size: 44,
        gesture: GestureId(1),
    });
    engine.submit(Command::EndGesture {
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

/// What a new engine shows for `name` at `size`.
fn alone(name: &str, size: u32) -> SizeCheck {
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json: golden(name) });
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    let pattern = &engine.scene().pattern;
    SizeCheck {
        size,
        state: pattern
            .print_state(&engine.scene().pieces, &engine.document().pieces)
            .expect("settled"),
        worst_seam_mm: pattern.worst_seam_mm(),
        seam_off: pattern.seam_off(),
        closure_short: pattern.closure_short(),
        apart: Vec::new(),
    }
}

fn clock() -> f64 {
    thread_local!(static START: Instant = Instant::now());
    START.with(|s| s.elapsed().as_secs_f64() * 1e3)
}

fn update(engine: &mut Engine) -> UiUpdate {
    engine
        .write_update_json()
        .map(|j| serde_json::from_str(j).expect("an update"))
        .unwrap_or_default()
}

/// What the UI sees of the engine: the table and its geometry, the body, the guide.
fn shown(engine: &Engine) -> (u32, Vec<f32>, u32, bool) {
    (
        engine.scene().pattern.view().revision,
        engine.pattern_geometry().to_vec(),
        engine.scene().body.revision(),
        engine.guide_view().printable,
    )
}

#[test]
fn every_size_is_what_a_new_engine_shows() {
    for name in ["gonna-guidata", "abito"] {
        let mut engine = engine_with(name);
        let before = shown(&engine);
        let doc = engine.document().clone();
        engine.submit(Command::CheckSizes {});
        engine.process();
        let view = engine.sizes_view().clone();
        assert!(
            !view.running,
            "{name}: without a clock the check runs at once"
        );
        assert_eq!(view.checks.len(), 9, "{name}");
        for (check, size) in view.checks.iter().zip(SIZES) {
            let want = alone(name, size);
            assert_eq!(check.size, size);
            assert_eq!(check.state, want.state, "{name} {size}");
            assert_eq!(
                check.worst_seam_mm.to_bits(),
                want.worst_seam_mm.to_bits(),
                "{name} {size}"
            );
            assert_eq!(
                check.state,
                SizeState::Ok,
                "{name} {size}: the golden garments hold"
            );
            assert!(check.worst_seam_mm < 1.0, "{name} {size}");
        }
        assert_eq!(shown(&engine), before, "{name}: the table of the UI moved");
        assert_eq!(engine.document(), &doc, "{name}: the document changed");
        let up = update(&mut engine);
        assert_eq!(up.sizes.as_ref(), Some(&view), "{name}: the section");
    }
}

/// A check with ease whose service body has no ease field yet (the garment opened and
/// checked without ease: the engine of the UI had no field to share, D122) builds the tree of
/// the field in a slice of its own (D148), and gives the check of an engine opened with the
/// ease, to the bit.
#[test]
fn a_first_field_made_ready_ahead_gives_the_same_check() {
    let mut want = engine_with("abito");
    want.submit(Command::CheckSizes {});
    want.process();
    let checks = want.sizes_view().checks.clone();

    let ease = want.document().fit.ease_mm;
    assert!(ease > 0.0, "the abito has ease");
    let mut cold = Engine::new();
    lang::italian(&mut cold);
    let json = golden("abito").replace("\"easeMm\": 5.0", "\"easeMm\": 0.0");
    cold.submit(Command::LoadDocument { json });
    cold.submit(Command::ApplySize {
        size: 44,
        gesture: GestureId(1),
    });
    cold.submit(Command::EndGesture {
        gesture: GestureId(1),
    });
    cold.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut cold);
    assert!(cold.document().fit.ease_mm <= 0.0, "opened without ease");
    cold.set_clock(Some(clock));
    cold.submit(Command::CheckSizes {});
    while {
        cold.process();
        cold.sizes_view().running
    } {}
    cold.submit(Command::Edit {
        edit: Edit::SetEase { mm: ease },
        gesture: None,
    });
    settle(&mut cold);
    cold.submit(Command::CheckSizes {});
    while {
        cold.process();
        cold.sizes_view().running
    } {}
    assert_eq!(cold.sizes_view().checks, checks);
}

#[test]
fn with_a_clock_the_check_comes_in_slices_and_the_table_stays() {
    let mut engine = engine_with("gonna-guidata");
    engine.submit(Command::CheckSizes {});
    engine.process();
    let unclocked = engine.sizes_view().clone();

    let mut engine = engine_with("gonna-guidata");
    engine.set_clock(Some(clock));
    let before = shown(&engine);
    engine.submit(Command::CheckSizes {});
    engine.process();
    let first = update(&mut engine);
    assert!(first.sizes.expect("the section").running);
    let mut slices = 1;
    while engine.sizes_view().running {
        engine.process();
        assert_eq!(shown(&engine), before, "the table of the UI moved");
        slices += 1;
        assert!(slices < 10_000, "the check does not end");
    }
    assert!(slices > 9, "{slices} slices: at least one per size");
    assert_eq!(engine.sizes_view(), &unclocked);
}

thread_local! {
    /// The time of [`tick`] and how long each reading of it takes, ms.
    static TICK: std::cell::Cell<(f64, f64)> = const { std::cell::Cell::new((0.0, 0.0)) };
}

/// A clock driven by its readings: how the work falls into slices is then a property of the
/// code, not of the machine.
fn tick() -> f64 {
    let (now, step) = TICK.get();
    TICK.set((now + step, step));
    now
}

/// The check in slices is the check in one update, to the bit, whatever the slices: from a
/// clock that stands still (every unit fits) to one by which no second unit ever does. What
/// it keeps of every size too: the PDF of the nine sizes nested is the same bytes.
#[test]
fn the_check_in_slices_is_the_check_in_one_update() {
    let print = |engine: &mut Engine| {
        engine.submit(Command::ExportPdf {
            paper: Paper::A0,
            title: None,
            sizes: Box::new(SIZES.to_vec()),
        });
        settle(engine);
        engine.take_export()
    };
    for name in ["gonna-guidata", "abito"] {
        let mut whole = engine_with(name);
        whole.submit(Command::CheckSizes {});
        whole.process();
        let want = whole.sizes_view().clone();
        let pdf = print(&mut whole);
        assert!(pdf.starts_with(b"%PDF-"), "{name}");
        let mut counts = Vec::new();
        for step in [0.0, 0.05, 0.4, 10.0] {
            TICK.set((0.0, step));
            let mut engine = engine_with(name);
            engine.set_clock(Some(tick));
            engine.submit(Command::CheckSizes {});
            let mut slices = 0;
            while {
                engine.process();
                engine.sizes_view().running
            } {
                slices += 1;
                assert!(
                    slices < 100_000,
                    "{name}, {step} ms: the check does not end"
                );
            }
            assert_eq!(engine.sizes_view(), &want, "{name}, {step} ms");
            assert!(print(&mut engine) == pdf, "{name}, {step} ms: the PDF");
            counts.push(slices);
        }
        assert!(counts[0] < counts[3], "the clock cuts the work: {counts:?}");
    }
}

#[test]
fn the_check_is_of_the_document_not_of_the_size_shown() {
    let mut engine = engine_with("gonna-guidata");
    engine.submit(Command::CheckSizes {});
    engine.process();
    let done = engine.sizes_view().clone();
    assert_eq!(done.checks.len(), 9);

    // A size, a measurement it sets: the check stays.
    engine.submit(Command::ApplySize {
        size: 50,
        gesture: GestureId(2),
    });
    engine.submit(Command::Edit {
        edit: Edit::SetMeasurement {
            key: Measurement::Waist,
            value_mm: 800.0,
        },
        gesture: None,
    });
    settle(&mut engine);
    assert_eq!(engine.sizes_view(), &done);
    // Asking again for the same document does nothing.
    engine.submit(Command::CheckSizes {});
    engine.process();
    assert_eq!(engine.sizes_view(), &done);

    // A measurement no size sets: emptied, not started again.
    engine.submit(Command::Edit {
        edit: Edit::SetMeasurement {
            key: Measurement::Height,
            value_mm: 1700.0,
        },
        gesture: None,
    });
    engine.process();
    let up = update(&mut engine);
    let sizes = up.sizes.expect("the section");
    assert!(sizes.checks.is_empty() && !sizes.running);

    // Asked again, it runs; the ease changed in the middle starts it again, after the update
    // of the change.
    engine.set_clock(Some(clock));
    engine.submit(Command::CheckSizes {});
    for _ in 0..12 {
        engine.process();
    }
    assert!(engine.sizes_view().running);
    engine.submit(Command::Edit {
        edit: Edit::SetEase { mm: 4.0 },
        gesture: None,
    });
    engine.process();
    assert!(engine.sizes_view().running && engine.sizes_view().checks.is_empty());
    engine.set_clock(None);
    engine.process();
    let fresh = engine.sizes_view().clone();
    assert!(!fresh.running && fresh.checks.len() == 9);

    let mut other = Engine::new();

    lang::italian(&mut other);
    other.submit(Command::LoadDocument {
        json: golden("gonna-guidata"),
    });
    other.process();
    for edit in [
        Edit::SetMeasurement {
            key: Measurement::Height,
            value_mm: 1700.0,
        },
        Edit::SetEase { mm: 4.0 },
    ] {
        other.submit(Command::Edit {
            edit,
            gesture: None,
        });
    }
    other.process();
    other.submit(Command::CheckSizes {});
    other.process();
    assert_eq!(
        other.sizes_view(),
        &fresh,
        "the check of the document as it is now"
    );
}

#[test]
fn the_table_says_the_fabric_and_the_order_of_sewing() {
    let mut engine = engine_with("gonna-guidata");
    let up = {
        engine.mark_all_dirty();
        engine.process();
        update(&mut engine)
    };
    let view = up.pattern.expect("the table");
    match view.fabric {
        Some(FabricView::Need {
            length_mm,
            folded_mm,
            width_mm,
            ..
        }) => {
            assert!((width_mm - 1400.0).abs() < 1e-9);
            assert!((1000.0..2000.0).contains(&length_mm), "{length_mm}");
            assert!(folded_mm <= length_mm);
            // The margin for the washing is in the length (D117): the cover says the same
            // length, rounded up to the 10 cm, and says the margin is in it.
            engine.submit(Command::ExportPdf {
                paper: Paper::A0,
                title: None,
                sizes: Box::default(),
            });
            engine.process();
            let cover = pdf_read::read(&engine.take_export()).pages[0]
                .texts
                .join(" ");
            let dm = ((length_mm - 1e-6) / 100.0).ceil();
            // A whole metre is "1 m", as `fabricMetres` says it too.
            let metres = if dm % 10.0 == 0.0 {
                format!("{}", dm / 10.0)
            } else {
                format!("{},{}", (dm / 10.0).floor(), dm % 10.0)
            };
            assert!(
                cover.contains(&format!(
                    "Ti serve {metres} m di tela alta 140 cm, compreso un margine per il lavaggio"
                )),
                "{cover}"
            );
        }
        other => panic!("no fabric: {other:?}"),
    }
    let kinds: Vec<_> = view
        .sewing
        .iter()
        .map(|s| (s.kind, s.label, s.count))
        .collect();
    assert_eq!(
        kinds,
        [
            (SewingStepKind::Seam, 0, 1),
            (SewingStepKind::Close, 1, 1),
            (SewingStepKind::Zip, 0, 0),
            (SewingStepKind::WaistStrip, 0, 0),
            (SewingStepKind::Hem, 0, 0)
        ],
        "the side, the centre back, its zip, the strip of the waist, the hem"
    );
    // Every seam of the table is in one step.
    let sewn: u32 = view.sewing.iter().map(|s| s.count).sum();
    assert_eq!(sewn as usize, view.seams.len());
}
