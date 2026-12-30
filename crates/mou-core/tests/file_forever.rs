//! Files kept for ever (M5-T07, criterion 5). Each file in `tests/files/` was saved by the
//! code of its milestone with `write_project`, and it must open for as long as the product
//! lives: the same pieces, the same seams, and saved again the same bytes.
//!
//! THESE FILES ARE NEVER REGENERATED. If a test here fails, the code is wrong or a
//! migration is missing (`file::upgrade`): not the file. Do not rewrite them, do not update
//! the numbers below to what the code gives now.
//!
//! One exception, which does not loosen the rule for the next time. On 24 December 2026 the
//! user accepted that garments saved with an ease open narrower where they hang from: at the
//! waist (D191) and at the bust (D193), because with the whole ease there they slid down the
//! body. Of the files here only `m7-pantaloni` hangs so, from the waist: its numbers are those
//! with D191, and with `HOLD_WAIST` off it still gives the old ones. No file was touched and no
//! other row changed. Another exception needs the same: a decision in `docs/DECISIONS.md` and
//! the user's yes to it.

use mou_core::file::{BodyStamp, read_project, write_project};
use mou_core::{Command, Document, Engine, PatternView};

/// A file kept: its text, how many pieces it makes and the two sides of every seam as
/// sewn, mm (to the micron).
struct Kept {
    name: &'static str,
    text: &'static str,
    pieces: usize,
    seams: &'static [[f64; 2]],
}

const KEPT: [Kept; 4] = [
    // Saved at the end of M3: the dress, mirror on, darts, centre back open, the hem opened
    // to a fan, an ease of 5 mm, Tela.
    Kept {
        name: "m3-abito",
        text: include_str!("../../../tests/files/m3-abito.mou.json"),
        pieces: 4,
        seams: &[
            [129.932, 129.934],
            [143.463, 143.462],
            [62.04, 62.041],
            [67.322, 67.322],
            [50.949, 50.949],
            [119.752, 119.756],
            [173.476, 173.477],
            [85.463, 85.462],
            [336.643, 336.643],
            [117.122, 117.124],
            [69.185, 69.185],
            [91.416, 91.411],
            [98.139, 98.14],
            [539.103, 539.101],
            [538.934, 538.934],
        ],
    },
    // Saved at the end of M4: the bodice with a sleeve gathered into its armhole, Seta,
    // another ease.
    Kept {
        name: "m4-corpetto-manica-seta",
        text: include_str!("../../../tests/files/m4-corpetto-manica-seta.mou.json"),
        pieces: 3,
        seams: &[
            [128.188, 128.188],
            [148.453, 148.453],
            [57.502, 57.505],
            [70.683, 70.684],
            [52.133, 52.133],
            [118.486, 118.491],
            [172.204, 172.204],
            [93.774, 93.775],
            [195.056, 195.063],
            [237.891, 237.893],
            [89.597, 89.596],
        ],
    },
    // The trousers and the jumpsuit of M7 as they were drawn before the surface of the legs
    // changed (D164, the goldens of 80cd302, put in the envelope afterwards): the lines are
    // points of the body, so they open on the new surface, with the lengths they have there. The trousers have those of
    // D191: see the exception at the top.
    Kept {
        name: "m7-pantaloni",
        text: include_str!("../../../tests/files/m7-pantaloni.mou.json"),
        pieces: 2,
        seams: &[
            [356.0, 356.0],
            [219.827, 219.821],
            [716.322, 716.322],
            [662.593, 662.592],
            [179.457, 179.456],
            [35.602, 35.602],
            [376.445, 376.445],
        ],
    },
    Kept {
        name: "m7-tuta",
        text: include_str!("../../../tests/files/m7-tuta.mou.json"),
        pieces: 4,
        seams: &[
            [128.756, 128.756],
            [146.873, 146.873],
            [59.009, 59.01],
            [69.561, 69.561],
            [51.817, 51.817],
            [118.901, 118.903],
            [172.624, 172.625],
            [90.99, 90.991],
            [338.958, 338.958],
            [121.549, 121.551],
            [71.73, 71.727],
            [355.914, 355.914],
            [97.964, 97.962],
            [100.186, 100.185],
            [218.951, 218.955],
            [716.324, 716.323],
            [662.593, 662.592],
            [176.053, 176.052],
            [35.602, 35.602],
            [371.798, 371.798],
        ],
    },
];

fn update_view(engine: &mut Engine) -> PatternView {
    engine.mark_all_dirty();
    engine.process();
    let json = engine
        .write_update_json()
        .expect("a full update")
        .to_owned();
    let update: mou_core::UiUpdate = serde_json::from_str(&json).expect("an update");
    update.pattern.expect("the pattern table")
}

fn numbers(kept: &Kept, body: BodyStamp) -> (usize, Vec<[f64; 2]>) {
    let mut engine = Engine::new();
    assert_eq!(engine.body_stamp(), body);
    engine.submit(Command::LoadDocument {
        json: kept.text.to_owned(),
    });
    engine.process();
    engine.submit(Command::SetMode {
        mode: mou_core::Mode::Pattern,
    });
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "never settles"
    );
    let view = update_view(&mut engine);
    let round = |x: f64| (x * 1000.0).round() / 1000.0;
    (
        view.pieces.len(),
        view.seams.iter().map(|s| s.sewn_mm.map(round)).collect(),
    )
}

#[test]
fn the_kept_files_open_with_their_pattern_and_save_the_same_bytes() {
    let body = Engine::new().body_stamp();
    for kept in &KEPT {
        let doc: Document =
            read_project(kept.text, body).unwrap_or_else(|e| panic!("{}: {e}", kept.name));
        let mut again = String::new();
        write_project(&doc, body, &mut again);
        assert!(
            again == kept.text,
            "{}: saved again, other bytes",
            kept.name
        );

        let (pieces, seams) = numbers(kept, body);
        assert_eq!(pieces, kept.pieces, "{}: pieces", kept.name);
        assert_eq!(seams.len(), kept.seams.len(), "{}: seams", kept.name);
        for (k, (found, want)) in seams.iter().zip(kept.seams).enumerate() {
            for side in 0..2 {
                assert!(
                    (found[side] - want[side]).abs() < 2e-3,
                    "{}: seam {k} side {side}: {} mm, kept {} mm",
                    kept.name,
                    found[side],
                    want[side]
                );
            }
        }
    }
}

/// The garments with legs from before D164 at the ends of the sizes and in the middle: every
/// piece flattens and every seam matches.
#[test]
fn the_legs_from_before_the_new_surface_hold_at_every_size() {
    for kept in KEPT.iter().filter(|k| k.name.starts_with("m7-")) {
        for size in [38, 44, 54] {
            let mut engine = Engine::new();
            engine.submit(Command::LoadDocument {
                json: kept.text.to_owned(),
            });
            engine.submit(Command::ApplySize {
                size,
                gesture: mou_core::GestureId(1),
            });
            engine.submit(Command::SetMode {
                mode: mou_core::Mode::Pattern,
            });
            assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
            let view = update_view(&mut engine);
            assert_eq!(view.pieces.len(), kept.pieces, "{} {size}", kept.name);
            assert_eq!(view.seams.len(), kept.seams.len(), "{} {size}", kept.name);
            for (k, seam) in view.seams.iter().enumerate() {
                let off = (seam.sewn_mm[0] - seam.sewn_mm[1]).abs();
                assert!(off < 1.0, "{} {size}: seam {k} off {off} mm", kept.name);
            }
        }
    }
}
