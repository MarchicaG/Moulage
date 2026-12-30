//! Every hem of every golden garment, taken up by as much as 200 mm and let down by as much as 300, at
//! the nine sizes: it is cut. Only a long sleeve let down well beyond the hand is not, its two sides
//! meeting under it, and the table says so in the frame of the drag, not at the print.
//!
//! The shirt was refused at 48, 50 and 54 with its hem taken up: the bust dart lies across the front, and
//! too few slits from the hem pass its tip (`mou_pattern::spread`, `FEW_TURN_TAN`).

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use mou_core::{
    Command, CurveId, Edit, Engine, NotPrintable, PatternRefusal, PrintMissing, PrintMissingWhy,
};
use sim_garment::garment;

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
/// The hems of the long sleeves.
const LONG_SLEEVES: [(&str, CurveId); 3] = [
    ("abito-lungo", CurveId(15)),
    ("camicia", CurveId(11)),
    ("corpetto-manica-lunga", CurveId(11)),
];
/// A sleeve is let down by this much at least at every size, mm.
const SLEEVE_MM: f64 = 140.0;

fn drop_of(engine: &Engine, curve: CurveId) -> f64 {
    let mut drops = engine.document().edges.drops();
    drops.find(|d| d.0 == curve).map_or(0.0, |d| d.1)
}

fn missing(engine: &Engine) -> Option<PrintMissing> {
    let scene = engine.scene();
    let pieces = &engine.document().pieces;
    scene.pattern.print_missing(&scene.pieces, pieces)
}

fn refused(engine: &Engine) -> Vec<PatternRefusal> {
    let pieces = &engine.scene().pattern.view().pieces;
    pieces.iter().filter_map(|p| p.refused).collect()
}

/// What is wrong with the hems of `name` at every size.
fn wrong(name: &str) -> Vec<String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let text = std::fs::read_to_string(root.join(name).join("project.json")).expect("a garment");
    let mut bad = Vec::new();
    for size in SIZES {
        let mut engine = garment(&text, size);
        let edges = engine.scene().pattern.view().pieces.iter();
        let hems = edges.flat_map(|p| &p.edges).filter(|e| e.hem);
        let mut hems: Vec<CurveId> = hems.map(|e| e.curve).collect();
        hems.sort_unstable_by_key(|c| c.0);
        hems.dedup();
        for curve in hems {
            let was = drop_of(&engine, curve);
            for by in (-10..=15).map(|k| 20.0 * f64::from(k)) {
                let mm = was + by;
                if mm < 0.0 {
                    continue;
                }
                let what = format!("{name} {size} line {} by {by}", curve.0);
                let edit = Edit::SetCurveDrop { curve, mm };
                let gesture = None;
                engine.submit(Command::Edit { edit, gesture });
                engine.process();
                let said = refused(&engine);
                assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
                let missing = missing(&engine);
                if said.is_empty() != missing.is_none() || said != refused(&engine) {
                    bad.push(format!("{what}: dragged {said:?}, printed {missing:?}"));
                }
                let seams = &engine.scene().pattern.view().seams;
                if missing.is_none() && seams.iter().any(|s| s.diff_mm.is_some()) {
                    bad.push(format!("{what}: a seam that does not match"));
                }
                let sides_meet = matches!(
                    missing,
                    Some(PrintMissing {
                        why: PrintMissingWhy::Blocked {
                            why: NotPrintable::HemRefused { .. }
                        },
                        ..
                    })
                );
                let sleeve = LONG_SLEEVES.contains(&(name, curve)) && by > SLEEVE_MM;
                if missing.is_some() && !(sides_meet && sleeve) {
                    bad.push(format!("{what}: {missing:?}"));
                }
            }
            let mm = was;
            let edit = Edit::SetCurveDrop { curve, mm };
            let gesture = None;
            engine.submit(Command::Edit { edit, gesture });
            engine.settle();
        }
    }
    bad
}

#[test]
fn every_hem_goes_up_and_down() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let names = std::fs::read_dir(root).expect("the garments");
    let names: Vec<String> = names
        .map(|dir| dir.expect("a garment").path())
        .filter(|dir| dir.join("project.json").exists())
        .filter_map(|dir| dir.file_name()?.to_str().map(str::to_owned))
        .collect();
    assert!(names.len() >= 19, "{names:?}");
    let bad: Vec<String> = std::thread::scope(|scope| {
        let parts = names.chunks(names.len().div_ceil(4));
        let parts = parts.map(|part| scope.spawn(|| part.iter().flat_map(|n| wrong(n)).collect()));
        let parts: Vec<std::thread::ScopedJoinHandle<'_, Vec<String>>> = parts.collect();
        let parts = parts.into_iter();
        parts
            .flat_map(|part| part.join().expect("a scan"))
            .collect()
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
