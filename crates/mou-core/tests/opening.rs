//! The opening left to put the garment on (D116, G2 of the review of M5): a garment closed
//! all round by the seams of a centre is sewn there from below up to the line of the hips, and
//! left open above for the zip. The core says how much in the order of sewing (the table and
//! the cover of the PDF) and marks the place with a notch on the piece.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use mou_core::{Command, Engine, GestureId, Mode, OpeningView, Paper, SewingStepKind, UiUpdate};

fn golden(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn load(name: &str, size: u32) -> Engine {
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
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine
}

/// The steps that join the halves, with their opening, as the table says them.
fn closing(engine: &mut Engine) -> Vec<(u32, Option<OpeningView>)> {
    engine.mark_all_dirty();
    engine.process();
    let json = engine.write_update_json().expect("an update").to_owned();
    let update: UiUpdate = serde_json::from_str(&json).expect("an update");
    update
        .pattern
        .expect("the table")
        .sewing
        .iter()
        .filter(|s| s.kind == SewingStepKind::Close)
        .map(|s| (s.label, s.opening))
        .collect()
}

/// The notches drawn on the pieces, and those of the seams.
fn notches(engine: &Engine) -> (usize, usize) {
    let pattern = &engine.scene().pattern;
    let drawn = pattern
        .seam_pieces()
        .map(|id| pattern.notches(id).map_or(0, <[_]>::len))
        .sum();
    (drawn, pattern.seams().notches.len())
}

/// The order of sewing on the cover of the PDF on A0, as one line.
/// The words of the pages before the first sheet.
fn covers(pdf: &pdf_read::Pdf) -> Vec<&str> {
    let sheet = |t: &String| t.contains(" \u{B7} foglio ");
    let cover = pdf.pages.iter().take_while(|p| !p.texts.iter().any(sheet));
    cover
        .flat_map(|p| p.texts.iter().map(String::as_str))
        .collect()
}

fn cover(engine: &mut Engine) -> String {
    let _ = engine.write_update_json();
    engine.submit(Command::ExportPdf {
        paper: Paper::A0,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let pdf = pdf_read::read(&engine.take_export());
    covers(&pdf).join(" ")
}

/// The dress: its back is the bodice (all above the hips, left open whole) and the skirt
/// (sewn from the hem up to the hips, the drop of its hem hanging below the body): one zip
/// from the neck down to the mark. The first step says the opening whole, the second only
/// what is open of the skirt, never more than its seam (N4 of the review M5-2).
#[test]
fn the_dress_opens_down_its_back_to_the_hips() {
    for size in [38, 44, 54] {
        let mut engine = load("abito", size);
        let steps = closing(&mut engine);
        let open: Vec<OpeningView> = steps.iter().filter_map(|s| s.1).collect();
        assert_eq!(
            open.len(),
            2,
            "{size}: the back of bodice and skirt: {steps:?}"
        );
        assert!(open.iter().all(|o| o.back), "{size}: on the back");
        assert!(open[0].whole && !open[1].whole, "{size}: {open:?}");
        assert_eq!(open[0].total_mm, open[1].total_mm);
        assert!((open[0].open_mm + open[1].open_mm - open[0].total_mm).abs() < 1e-9);
        // From the neck to the hips of a woman: about half a metre.
        assert!(
            (450.0..700.0).contains(&open[0].total_mm),
            "{size}: {} mm",
            open[0].total_mm
        );
        // What is said of the skirt is less than its seam.
        let skirt = seam_len(&mut engine, steps[1].0);
        assert!(open[1].open_mm < skirt, "{size}: {open:?}, {skirt} mm");
        // The front is on the fold: the back is all that joins the halves.
        assert_eq!(steps.len(), 2, "{size}: {steps:?}");
        let (drawn, of_seams) = notches(&engine);
        assert_eq!(drawn, of_seams, "{size}: the mark is not a notch");
        let said = cover(&mut engine);
        let (total, skirt) = (
            (open[0].total_mm / 10.0).round(),
            (open[1].open_mm / 10.0).round(),
        );
        assert!(
            said.contains(&format!(
                "7. Il centro dietro resta aperto dal bordo finito in alto del capo fino al \
                 cerchietto con scritto \u{AB}apertura\u{BB} ({total} cm in tutto), per infilare il \
                 capo: l\u{EC} va la cerniera. Non cucire I. 8. Unisci le due met\u{E0}: cuci O con O \
                 dal basso fino al cerchietto con scritto \u{AB}apertura\u{BB} (a {skirt} cm dalla \
                 cima di questa cucitura, non dall'alto del capo). Pi\u{F9} su resta aperta"
            )),
            "{size}: {said}"
        );
    }
}

/// The mark of the opening is a circle on the seam line with "apertura" beside it, not a
/// notch (N1 of the review M5-2): on the PDF, one per size, the word once; on the table, eight
/// strokes round it with the notches.
#[test]
fn the_mark_of_the_opening_is_not_a_notch() {
    for sizes in [vec![], vec![42, 44, 46]] {
        let mut engine = load("gonna-guidata", 44);
        let _ = engine.write_update_json();
        let want = sizes.len().max(1);
        engine.submit(Command::ExportPdf {
            paper: Paper::A0,
            title: None,
            sizes: Box::new(sizes),
        });
        engine.process();
        let pdf = pdf_read::read(&engine.take_export());
        // The first sheet, after the cover.
        let page = pdf
            .pages
            .iter()
            .find(|p| p.texts.iter().any(|t| t.contains(" \u{B7} foglio ")));
        let page = page.expect("a sheet");
        let circles: Vec<_> = page.paths.iter().filter(|p| p.curved).collect();
        assert_eq!(circles.len(), want, "{circles:?}");
        for c in &circles {
            // Closed, about 6 mm across, not as thick as a notch nor straight as one.
            let (lo, hi) = c.pts.iter().fold(
                (glam::DVec2::splat(f64::MAX), glam::DVec2::splat(f64::MIN)),
                |(lo, hi), p| (lo.min(*p), hi.max(*p)),
            );
            assert!(c.pts.first().unwrap().distance(*c.pts.last().unwrap()) < 1e-6);
            assert!(((hi - lo).x - 6.0).abs() < 0.1 && ((hi - lo).y - 6.0).abs() < 0.1);
            assert!((c.width_mm - 0.3).abs() < 1e-3 && !c.is_cut() && !c.dashed);
        }
        assert!(
            page.paths
                .iter()
                .filter(|p| !p.curved)
                .all(|p| (p.width_mm - 0.3).abs() > 1e-3),
            "nothing else is drawn as the mark"
        );
        assert_eq!(page.texts.iter().filter(|t| *t == "apertura").count(), 1);
    }
    // The table: the notches of the seams, and eight strokes of the mark.
    let mut engine = load("gonna-guidata", 44);
    engine.mark_all_dirty();
    engine.process();
    let json = engine.write_update_json().expect("an update").to_owned();
    let view = serde_json::from_str::<UiUpdate>(&json)
        .expect("an update")
        .pattern
        .expect("the table");
    let shown: u32 = view.pieces.iter().map(|p| p.notches.count).sum();
    let (drawn, _) = notches(&engine);
    assert_eq!(shown as usize, 2 * drawn + 16);
}

/// The length of the seam of `label`, as printed, mm.
fn seam_len(engine: &mut Engine, label: u32) -> f64 {
    engine.mark_all_dirty();
    engine.process();
    let json = engine.write_update_json().expect("an update").to_owned();
    let update: UiUpdate = serde_json::from_str(&json).expect("an update");
    let seam = update
        .pattern
        .expect("the table")
        .seams
        .into_iter()
        .find(|s| s.label == label)
        .expect("the seam");
    seam.sewn_mm[0].min(seam.sewn_mm[1])
}

/// A centre left open by the user: nothing more to leave open, no mark.
#[test]
fn a_centre_left_open_needs_no_opening() {
    let mut doc: serde_json::Value = serde_json::from_str(&golden("gonna-guidata")).expect("json");
    doc["edges"]["centres"][0]["kind"] = "open".into();
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument {
        json: doc.to_string(),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    assert!(closing(&mut engine).iter().all(|s| s.1.is_none()));
    let (drawn, of_seams) = notches(&engine);
    assert_eq!(drawn, of_seams);
    assert_eq!(engine.scene().pattern.openings().len(), 0);
}

/// Nested, each size has its notch and its length: the cover says each, once if they are equal.
#[test]
fn nested_sizes_each_say_their_opening() {
    let mut engine = load("gonna-guidata", 44);
    let _ = engine.write_update_json();
    engine.submit(Command::ExportPdf {
        paper: Paper::A0,
        title: None,
        sizes: Box::new(vec![42, 46]),
    });
    engine.process();
    let pdf = pdf_read::read(&engine.take_export());
    let said = covers(&pdf).join(" ");
    assert!(
        said.contains(
            "cuci B con B dal basso fino al cerchietto dell'apertura della tua taglia (a 23 cm \
             dalla cima di questa cucitura). Pi\u{F9} su il centro dietro resta aperto"
        ),
        "{said}"
    );
}

/// The guided skirt with its back on the fold too: a ring of fabric, no centre to open, the
/// waist shorter than the hips and the bust (N3 of the review M5-2). A note on the table and
/// on the cover; the print goes on.
#[test]
fn a_garment_closed_all_round_says_it_needs_an_opening() {
    let mut doc: serde_json::Value = serde_json::from_str(&golden("gonna-guidata")).expect("json");
    doc["edges"]["centres"][0]["kind"] = "fold".into();
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument {
        json: doc.to_string(),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    assert!(closing(&mut engine).iter().all(|s| s.1.is_none()));
    assert!(engine.scene().pattern.closed_around());
    engine.mark_all_dirty();
    engine.process();
    let json = engine.write_update_json().expect("an update").to_owned();
    let update: UiUpdate = serde_json::from_str(&json).expect("an update");
    assert!(update.pattern.expect("the table").closed_around);
    assert_eq!(
        update.guide.map(|g| g.printable),
        Some(true),
        "a note, not a block"
    );
    let said = cover(&mut engine);
    assert!(
        said.contains("Non passa dai fianchi: la vita \u{E8} ")
            && said.contains("Serve un'apertura di ")
            && said.contains(" cm sul lato sinistro, nella cucitura "),
        "{said}"
    );
}

/// No garment of `tests/golden/` nor example of the UI is closed with no way in: each has a
/// centre open or a seam at the centre, or is half a garment.
#[test]
fn no_reference_garment_is_closed_all_round() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("the golden garments")
        .flatten()
        .flat_map(|d| {
            ["project.json", "tracciata.json"]
                .map(|f| d.path().join(f))
                .into_iter()
                .filter(|p| p.exists())
        })
        .collect();
    files.sort();
    assert!(files.len() >= 9, "{files:?}");
    for path in files {
        let json = std::fs::read_to_string(&path).expect("a file");
        for size in [38, 44, 54] {
            let mut engine = Engine::new();
            lang::italian(&mut engine);
            engine.submit(Command::LoadDocument { json: json.clone() });
            engine.submit(Command::ApplySize {
                size,
                gesture: GestureId(1),
            });
            engine.submit(Command::SetMode {
                mode: Mode::Pattern,
            });
            assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
            assert!(
                !engine.scene().pattern.closed_around(),
                "{} {size}",
                path.display()
            );
        }
    }
}
