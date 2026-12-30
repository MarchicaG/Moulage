//! The waistband on a border that ends at a buttoned centre (M8, `docs/plans/M8-bottoni.md`, T4):
//! as long as the border and the lap at each end, the centres marked that far from its ends.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use mou_core::{Command, CurveId, Edit, Engine, GestureId, Mode, Paper};
use mou_pattern::band::{BAND_OVERLAP_MM, BandMark};

const WAIST: CurveId = CurveId(0);

#[test]
fn the_band_goes_past_the_centre_by_the_lap_at_both_ends() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/gonna-guidata/project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    let run = |engine: &mut Engine, command| {
        engine.submit(command);
        assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    };
    run(&mut engine, Command::LoadDocument { json });
    let mode = Mode::Pattern;
    run(&mut engine, Command::SetMode { mode });
    let edit = Edit::SetBand {
        curve: WAIST,
        mm: Some(40.0),
    };
    let gesture = None;
    run(&mut engine, Command::Edit { edit, gesture });
    let ring = engine.scene().pattern.bands().bands()[0].piece.ring_mm;

    for (mm, lap) in [(12, 15.0), (18, 18.0), (30, 30.0)] {
        let set = Command::SetButtons {
            curve: CurveId::CENTRE_FRONT,
            mm: Some(mm),
            gesture: GestureId(u32::from(mm)),
        };
        run(&mut engine, set);
        let held = engine.scene().pattern.laps().held().count();
        assert_eq!(held, 1, "{:?}", engine.scene().pattern.laps().laps());
        let band = &engine.scene().pattern.bands().bands()[0];
        assert_eq!(band.problem, None);
        let piece = &band.piece;
        assert!((piece.ring_mm - ring).abs() < 0.1, "the border is the same");
        assert!((piece.lap_mm - lap).abs() < 1e-9);
        let total: f64 = piece.parts.iter().map(|p| p.len_mm).sum();
        assert!((total - piece.ring_mm - 2.0 * lap).abs() < 1e-6);
        // The centre, a notch as far from each end as the lap.
        let (first, last) = (piece.notches[0], piece.notches[piece.notches.len() - 1]);
        let end = piece.parts[piece.parts.len() - 1].len_mm;
        for (notch, at) in [(first, lap), (last, end - lap)] {
            assert_eq!((notch.mark, notch.corner), (BandMark::Opening, false));
            assert!((notch.at_mm - at).abs() < 1e-6, "{notch:?}");
        }
    }

    // On A0, where no word is on two sheets.
    engine.submit(Command::ExportPdf {
        paper: Paper::A0,
        title: None,
        sizes: Box::new(Vec::new()),
    });
    engine.process();
    let pages = pdf_read::read(&engine.take_export()).pages;
    let said: Vec<&str> = (pages.iter().flat_map(|p| &p.texts))
        .map(String::as_str)
        .collect();
    let said = said.join(" ");
    // One at each end, on what is beyond the centre; the lap of the front has its own.
    let laps: Vec<_> = pages
        .iter()
        .flat_map(|p| &p.written)
        .filter(|w| w.text == "sormonta 3 cm")
        .collect();
    let apart = |a: &pdf_read::Written, b: &pdf_read::Written| (a.at - b.at).dot(a.along).abs();
    let pairs = (laps.iter().enumerate())
        .flat_map(|(k, a)| laps[..k].iter().map(move |b| apart(a, b)))
        .filter(|mm| (mm - ring - 30.0).abs() < 1.0);
    assert_eq!(pairs.count(), 1, "at both ends: {said}");
    assert!(said.contains("centro davanti"), "{said}");
    assert!(!said.contains("fine del capo"), "{said}");
    assert!(said.contains("anche sul cinturino"), "{said}");

    // Without buttons it is the band of an opening, or a ring.
    let set = Command::SetButtons {
        curve: CurveId::CENTRE_FRONT,
        mm: None,
        gesture: GestureId(99),
    };
    run(&mut engine, set);
    let piece = &engine.scene().pattern.bands().bands()[0].piece;
    assert!(piece.lap_mm.abs() < 1e-9);
    assert!([0.0, BAND_OVERLAP_MM].contains(&piece.overlap_mm));
}
