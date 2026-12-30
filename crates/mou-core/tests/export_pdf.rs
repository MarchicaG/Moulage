//! The print from the engine (M2-T30): `previewPrint` and `exportPdf` on the reference
//! garments at the sizes 38, 44 and 54, on A4 and A0, with the settings of their documents
//! (the skirt has its hem lengthened by 400 mm and a 30 mm margin on it).
//!
//! The file starts with `%PDF-`, has one page per sheet of the preview and a cover, is the
//! same bytes at a second export, and the same bytes from a new engine that opens the same
//! document and exports it with its curves and flattenings still pending under a slow
//! clock. The rejections: nothing to print, a piece too large for A0, a title that is not
//! a name (a piece that overlaps: the unit tests of the engine, which can force it).

#[path = "common/lang.rs"]
mod lang;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use std::sync::atomic::{AtomicU64, Ordering};

use make_golden::{
    CHECK_SIZES, GOLDEN_SIZE, Garment, apply_size, golden_dir, replay, replay_edges,
};
use mou_core::{
    Command, Document, Edit, Engine, Event, GestureId, Measurement, Mode, NotPrintable, PagesView,
    Paper, PieceId, RejectReason, UiUpdate,
};

fn document(garment: Garment) -> Document {
    let path = golden_dir().join(garment.dir()).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Frames until no curve is stale and no piece waits for its flattening, then one more.
fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
}

/// The update of the last frame, if any.
fn update(engine: &mut Engine) -> Option<UiUpdate> {
    let json = engine.write_update_json()?.to_owned();
    Some(serde_json::from_str(&json).expect("an update"))
}

/// A full update after one more frame.
fn full(engine: &mut Engine) -> UiUpdate {
    engine.mark_all_dirty();
    engine.process();
    update(engine).expect("a full update")
}

fn edit(engine: &mut Engine, edit: Edit, gesture: u32) {
    let gesture = GestureId(gesture);
    engine.submit(Command::Edit {
        edit,
        gesture: Some(gesture),
    });
    engine.submit(Command::EndGesture { gesture });
}

/// `garment` on the body of `size`, in the pattern mode, settled, with the margins and the
/// hem of its document.
fn garment_at(garment: Garment, size: u32) -> Engine {
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    let doc = document(garment);
    replay(&mut engine, &doc);
    replay_edges(&mut engine, &doc);
    if size != GOLDEN_SIZE {
        apply_size(&mut engine, size, 50);
    }
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

/// The print preview on `paper`, as the UI receives it.
fn preview(engine: &mut Engine, paper: Paper) -> PagesView {
    engine.submit(Command::PreviewPrint {
        paper: Some(paper),
        sizes: Box::default(),
    });
    settle(engine);
    full(engine)
        .pattern
        .expect("the table")
        .pages
        .expect("the preview")
}

/// Exports on `paper`: the event of the frame and the bytes taken.
fn export(engine: &mut Engine, paper: Paper, title: Option<&str>) -> (Event, Vec<u8>) {
    // Whatever was there before is not part of the frame of the export.
    let _ = update(engine);
    lang::italian(engine);
    engine.submit(Command::ExportPdf {
        paper,
        title: title.map(Box::from),
        sizes: Box::default(),
    });
    engine.process();
    let events = update(engine).expect("an update with the event").events;
    let event = events
        .into_iter()
        .find(|e| matches!(e, Event::ExportReady { .. } | Event::CommandRejected { .. }))
        .expect("the outcome of the export");
    let bytes = engine.take_export();
    assert_eq!(engine.take_export().len(), 0, "taken once");
    (event, bytes)
}

/// Pages of a PDF, counted in its bytes.
fn pdf_pages(bytes: &[u8]) -> usize {
    let text = String::from_utf8_lossy(bytes);
    text.matches("/Type /Page\n").count() + text.matches("/Type /Page ").count()
}

/// A clock that is a second later at every reading: every capped update does the least
/// it can (one curve, one unit of flattening).
fn slow_clock() -> f64 {
    static NOW: AtomicU64 = AtomicU64::new(0);
    #[allow(clippy::cast_precision_loss)]
    let now = NOW.fetch_add(1, Ordering::Relaxed) as f64;
    now * 1000.0
}

fn title(garment: Garment) -> &'static str {
    match garment {
        Garment::Skirt => "Gonna",
        Garment::Bodice => "Corpetto",
    }
}

#[test]
fn the_reference_garments_export_the_same_pdf_every_time() {
    for garment in Garment::ALL {
        for size in CHECK_SIZES {
            let mut engine = garment_at(garment, size);
            let pieces = engine.document().pieces.len();
            let mut a4 = Vec::new();
            for paper in [Paper::A4, Paper::A0] {
                let what = format!("{garment:?} {size} {paper:?}");
                let pages = preview(&mut engine, paper);
                assert_eq!(pages.paper, paper, "{what}");
                assert_eq!(pages.blocked, None, "{what}");
                assert_eq!(pages.pieces.len(), pieces, "{what}: every piece placed");
                assert_ne!(pages.sheets.len(), 0, "{what}");
                let (event, bytes) = export(&mut engine, paper, Some(title(garment)));
                let Event::ExportReady {
                    bytes: count,
                    pages: page_count,
                    paper: on,
                    size: body_size,
                    warnings,
                    ..
                } = event
                else {
                    panic!("{what}: {event:?}");
                };
                assert_eq!(warnings, pages.warnings, "{what}: as the preview");
                assert_eq!(on, paper, "{what}");
                assert_eq!(body_size, Some(size), "{what}");
                assert_eq!(count as usize, bytes.len(), "{what}");
                assert!(bytes.starts_with(b"%PDF-"), "{what}");
                // A cover, or two pages if the order of sewing does not fit on the first.
                let covers = page_count as usize - pages.sheets.len();
                assert!((1..=2).contains(&covers), "{what}: {covers}");
                assert_eq!(pdf_pages(&bytes), page_count as usize, "{what}");
                let text = String::from_utf8_lossy(&bytes);
                assert!(text.contains(&format!("Taglia {size}")), "{what}");
                assert!(text.contains("Tagliare 2: uno in specchio"), "{what}");
                assert!(!text.contains("Tagliare 1"), "{what}: every piece mirrored");
                let (_, again) = export(&mut engine, paper, Some(title(garment)));
                assert!(again == bytes, "{what}: the same bytes again");
                println!(
                    "{what}: {} sheets, {} bytes",
                    pages.sheets.len(),
                    bytes.len()
                );
                if paper == Paper::A4 {
                    a4 = bytes;
                }
            }

            // A new engine opens the same document and exports it at once, with every curve
            // stale and every flattening ahead of it, under a clock that caps everything.
            let json = serde_json::to_string(engine.document()).expect("a document");
            let mut fresh = Engine::new();
            lang::italian(&mut fresh);
            fresh.set_clock(Some(slow_clock));
            fresh.submit(Command::LoadDocument { json });
            fresh.submit(Command::SetMode {
                mode: Mode::Pattern,
            });
            for _ in 0..3 {
                fresh.process();
            }
            assert!(
                fresh.curves_pending() > 0 || fresh.pattern_pending() > 0,
                "{garment:?} {size}: something pending"
            );
            let (event, bytes) = export(&mut fresh, Paper::A4, Some(title(garment)));
            assert!(matches!(event, Event::ExportReady { .. }), "{event:?}");
            assert!(
                bytes == a4,
                "{garment:?} {size}: a new engine, things pending, the same bytes"
            );
        }
    }
}

#[test]
fn the_export_works_outside_the_pattern_mode_and_names_the_pattern() {
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    replay(&mut engine, &document(Garment::Bodice));
    // The body mode: the table was never looked at.
    let (event, bytes) = export(&mut engine, Paper::A0, None);
    assert!(
        matches!(
            event,
            Event::ExportReady {
                // The cover takes two.
                pages: 3,
                paper: Paper::A0,
                size: Some(GOLDEN_SIZE),
                ..
            }
        ),
        "{event:?}"
    );
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("(Cartamodello)"), "the default title");

    // A body that is no size of the table.
    engine.submit(Command::Edit {
        edit: Edit::SetMeasurement {
            key: mou_core::Measurement::Waist,
            value_mm: 733.0,
        },
        gesture: None,
    });
    let (event, bytes) = export(&mut engine, Paper::A0, Some("  Prova  "));
    assert!(
        matches!(event, Event::ExportReady { size: None, .. }),
        "{event:?}"
    );
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("Su misura"));
    assert!(text.contains("(Prova)"), "the title, trimmed");

    // A title that is not a name.
    let (event, bytes) = export(&mut engine, Paper::A4, Some("a\nb"));
    assert!(
        matches!(
            event,
            Event::CommandRejected {
                reason: RejectReason::InvalidName,
                ..
            }
        ),
        "{event:?}"
    );
    assert_eq!(bytes.len(), 0);
}

/// The rejection of an export, and the same reason in the preview.
fn refused(engine: &mut Engine, paper: Paper) -> NotPrintable {
    let (event, bytes) = export(engine, paper, None);
    assert_eq!(bytes.len(), 0, "no buffer");
    let Event::CommandRejected {
        reason: RejectReason::NotPrintable,
        print: Some(why),
        ..
    } = event
    else {
        panic!("{event:?}");
    };
    why
}

#[test]
fn nothing_to_print() {
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    assert_eq!(refused(&mut engine, Paper::A4), NotPrintable::NoPieces {});
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    let pages = preview(&mut engine, Paper::A4);
    assert_eq!(pages.blocked, Some(NotPrintable::NoPieces {}));
    assert_eq!((pages.sheets.len(), pages.pieces.len()), (0, 0));
}

#[test]
fn a_piece_too_large_for_a0_stops_only_the_a0() {
    let mut engine = garment_at(Garment::Skirt, GOLDEN_SIZE);
    let hem = engine
        .document()
        .edges
        .drops()
        .next()
        .map(|(curve, _)| curve)
        .expect("the drop of the skirt");
    // From the waist to the ankle and more: no A0 sheet holds it.
    edit(
        &mut engine,
        Edit::SetCurveDrop {
            curve: hem,
            mm: 900.0,
        },
        70,
    );
    settle(&mut engine);
    let why = refused(&mut engine, Paper::A0);
    let NotPrintable::TooLarge { piece } = why else {
        panic!("{why:?}");
    };
    assert!(engine.document().pieces.get(piece).is_some());
    let pages = preview(&mut engine, Paper::A0);
    assert_eq!(pages.blocked, Some(why));
    assert_eq!((pages.sheets.len(), pages.pieces.len()), (0, 0));
    // A4 tiles it.
    let pages = preview(&mut engine, Paper::A4);
    assert_eq!(pages.blocked, None);
    let (event, _) = export(&mut engine, Paper::A4, None);
    assert!(matches!(event, Event::ExportReady { .. }), "{event:?}");
}

#[test]
fn the_preview_follows_the_pieces_and_leaves_with_the_mode() {
    let mut engine = garment_at(Garment::Skirt, GOLDEN_SIZE);
    let before = preview(&mut engine, Paper::A4);
    // Every printed sheet is a printable area of A4, in the grid.
    for s in &before.sheets {
        assert!((s.max_mm[0] - s.min_mm[0] - 194.0).abs() < 1e-3, "{s:?}");
        assert!((s.max_mm[1] - s.min_mm[1] - 281.0).abs() < 1e-3, "{s:?}");
        assert!(s.row < before.rows && s.col < before.cols);
    }
    let hem = engine
        .document()
        .edges
        .drops()
        .next()
        .map(|(curve, _)| curve)
        .expect("the drop");
    // A longer skirt: the preview of the same frame has more paper.
    edit(
        &mut engine,
        Edit::SetCurveDrop {
            curve: hem,
            mm: 600.0,
        },
        90,
    );
    engine.process();
    let after = update(&mut engine)
        .and_then(|u| u.pattern)
        .and_then(|p| p.pages)
        .expect("the preview again, in the frame of the edit");
    assert_ne!(after, before);
    assert!(after.size_mm[1] > before.size_mm[1], "{after:?}");
    // Off.
    engine.submit(Command::PreviewPrint {
        paper: None,
        sizes: Box::default(),
    });
    engine.process();
    let pattern = update(&mut engine)
        .and_then(|u| u.pattern)
        .expect("the table");
    assert_eq!(pattern.pages, None);
    // On again, then another mode: off, and ignored there.
    let _ = preview(&mut engine, Paper::A0);
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.submit(Command::PreviewPrint {
        paper: Some(Paper::A4),
        sizes: Box::default(),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    assert_eq!(full(&mut engine).pattern.expect("the table").pages, None);
    // The ids of the preview are those of the table.
    let pages = preview(&mut engine, Paper::A4);
    let mut ids: Vec<PieceId> = pages.pieces.iter().map(|p| p.id).collect();
    ids.sort_unstable();
    assert_eq!(ids, engine.document().pieces.ids());
}

/// A print asked for inside a gesture that moves the body, with ease (review M3-d-1, M2):
/// the golden `corpetto-manica` at 44 with its ease of 10 mm, the bust dragged in a gesture
/// still open, the last `SetMeasurement` and `ExportPdf` in the same update. In the gesture
/// the ease field of an older shape stays (M3-d R2); the print rebuilds it, and is the same
/// bytes as a new engine that opens the same document.
#[test]
fn a_print_inside_a_gesture_with_ease_is_the_print_of_the_document() {
    let path = golden_dir()
        .join(make_golden::SLEEVE_GOLDEN_DIR)
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    assert_eq!(
        engine.document().fit.ease_mm,
        10.0,
        "the ease of the golden"
    );
    let bust = engine.document().avatar.measurements.get(Measurement::Bust);
    let gesture = GestureId(90);
    for step in 1..=4 {
        engine.submit(Command::Edit {
            edit: Edit::SetMeasurement {
                key: Measurement::Bust,
                value_mm: bust + 2.0 * f64::from(step),
            },
            gesture: Some(gesture),
        });
        engine.process();
    }
    let _ = update(&mut engine);
    engine.submit(Command::Edit {
        edit: Edit::SetMeasurement {
            key: Measurement::Bust,
            value_mm: bust + 10.0,
        },
        gesture: Some(gesture),
    });
    let (event, bytes) = export(&mut engine, Paper::A4, Some("Corpetto"));
    assert!(matches!(event, Event::ExportReady { .. }), "{event:?}");

    let json = serde_json::to_string(engine.document()).expect("a document");
    let mut fresh = Engine::new();
    lang::italian(&mut fresh);
    fresh.submit(Command::LoadDocument { json });
    fresh.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut fresh);
    let (event, expected) = export(&mut fresh, Paper::A4, Some("Corpetto"));
    assert!(matches!(event, Event::ExportReady { .. }), "{event:?}");
    println!(
        "in the gesture {} bytes, new engine {} bytes",
        bytes.len(),
        expected.len()
    );
    assert!(bytes == expected, "the print of the document");
}
