//! The nine sizes print together whatever edge the outline of a piece starts at: a cuff moves the end
//! of a sleeve up the mesh, and the piece of one size may then start at another edge than that of the
//! next (`scene::nest::turn`).

#[path = "common/collared.rs"]
#[allow(dead_code)]
mod collared;

use collared::{NECK, SIZES, WRIST, load, put, settle, shirt, view};
use mou_core::{Command, CurveId, Engine, GestureId, Paper};

/// The sleeve of the long dress ends elsewhere.
const DRESS_WRIST: CurveId = CurveId(15);

fn cuff(engine: &mut Engine, curve: CurveId, mm: f64) {
    let gesture = GestureId(91);
    let mm = Some(mm);
    engine.submit(Command::SetCuff { curve, mm, gesture });
    engine.submit(Command::EndGesture { gesture });
    settle(engine);
    let [own] = view(engine).cuffs[..] else {
        panic!("{:?}", view(engine).cuffs);
    };
    assert_eq!(own.problem, None);
}

/// The nine sizes nested, or why not.
fn print(engine: &mut Engine) -> Result<Vec<u8>, String> {
    engine.submit(Command::CheckSizes {});
    settle(engine);
    engine.submit(Command::ExportPdf {
        paper: Paper::A0,
        title: None,
        sizes: Box::new(SIZES.to_vec()),
    });
    engine.process();
    let pdf = engine.take_export();
    if pdf.is_empty() {
        Err(engine.write_update_json().unwrap_or_default().to_owned())
    } else {
        Ok(pdf)
    }
}

/// The short sleeve with the cuff a tap gives it: at size 38 it starts at another edge.
#[test]
fn a_short_sleeve_with_its_cuff_prints_at_every_size() {
    let mut engine = load("camicetta", 44);
    cuff(&mut engine, WRIST, 60.0);
    assert!(
        view(&engine).cuffs[0].height_mm >= 55.0,
        "as high as it goes"
    );
    let pdf = print(&mut engine).unwrap_or_else(|why| panic!("{why:.900}"));
    assert!(pdf.starts_with(b"%PDF-"));
}

/// Collars and cuffs, low, as a tap puts them and as high as they go.
#[test]
fn every_garment_with_a_collar_and_cuffs_prints_at_every_size() {
    let shirts = ["camicetta", "corpetto-manica", "corpetto-manica-lunga"];
    for name in shirts.into_iter().chain(["abito-lungo"]) {
        for mm in [30.0, 55.0, 100.0] {
            let mut engine;
            if name == "abito-lungo" {
                engine = load(name, 44);
                put(&mut engine);
                cuff(&mut engine, DRESS_WRIST, mm);
            } else {
                engine = shirt(name, 44, true);
                collared::cuff(&mut engine, WRIST, None);
                cuff(&mut engine, WRIST, mm);
            }
            let [collar] = view(&engine).collars[..] else {
                panic!("{name}");
            };
            assert_eq!((collar.curve, collar.problem), (NECK, None), "{name}");
            if let Err(why) = print(&mut engine) {
                panic!("{name} {mm}: {why:.900}");
            }
        }
    }
}
