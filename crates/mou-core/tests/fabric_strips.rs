//! The fabric to buy has room for the strips the cover says to cut for the borders
//! (`mou_pattern::strips`), laid on what the pieces leave: the table and the cover say the same
//! length, never more than 10 cm over what the pieces alone take, and a border with a facing or a
//! waistband asks for nothing.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use mou_core::{Command, CurveId, Edit, Engine, FabricView, FlounceSpec, GestureId, Mode, Paper};
use mou_pattern::sheet::fabric_steps;

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn load(name: &str, size: u32) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

fn length(engine: &Engine) -> f64 {
    match engine.scene().pattern.view().fabric {
        Some(FabricView::Need { length_mm, .. }) => length_mm,
        ref other => panic!("no fabric: {other:?}"),
    }
}

fn cover(engine: &mut Engine, sizes: &[u32]) -> String {
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    for _ in 0..mou_core::SETTLE_MAX_UPDATES {
        engine.process();
        let pdf = engine.take_export();
        if !pdf.is_empty() {
            // The cover may go on to a second page.
            let pages = pdf_read::read(&pdf).pages;
            let texts = pages.iter().take(2).flat_map(|p| p.texts.clone());
            return texts.collect::<Vec<_>>().join(" ");
        }
    }
    panic!("no PDF: {:?}", engine.write_update_json());
}

#[test]
fn the_table_and_the_cover_have_room_for_the_strips() {
    for (name, size, dm) in [
        // 0.6 m for the pieces alone, at every size; the strips do not all fit beside them.
        ("corpetto-piega", 38, 6.0),
        ("corpetto-piega", 44, 7.0),
        ("corpetto-piega", 54, 7.0),
        ("abito", 44, 18.0),
    ] {
        let mut engine = load(name, size);
        let long = length(&engine);
        assert_eq!(fabric_steps(long), dm, "{name} {size}: {long}");
        let metres = format!("Ti serve {:.1} m di tela", dm / 10.0).replace('.', ",");
        let said = cover(&mut engine, &[]);
        assert!(said.contains(&metres), "{name} {size}: {said}");
        assert!(said.contains("in sbieco"), "{name} {size}: {said}");
    }
}

/// With a facing on every border no strip is said, nor where to cut it, and none is counted.
#[test]
fn a_border_with_a_facing_adds_nothing() {
    let mut engine = load("corpetto-piega", 54);
    let borders = engine.scene().pattern.view().faceable.clone();
    assert!(borders.len() > 1, "{borders:?}");
    for &curve in &borders {
        engine.submit(Command::Edit {
            edit: Edit::SetFacing {
                curve,
                mm: Some(60.0),
            },
            gesture: None,
        });
        settle(&mut engine);
    }
    let said = cover(&mut engine, &[]);
    // "Striscia" alone is also what a facing is said to be.
    for strip in ["in sbieco", "Come finire i bordi", "Taglia quest"] {
        assert!(!said.contains(strip), "{strip}: {said}");
    }
}

/// Where the strips are cut, and that a strip on the bias may be joined, are said beside their
/// lengths; of a straight one alone there is nothing to join.
#[test]
fn the_cover_says_where_the_strips_are_cut() {
    let dress = cover(&mut load("abito", 44), &[]);
    let after = "Taglia queste strisce dopo i pezzi del cartamodello: apri la tela e usa quella che \
                 avanza, accanto ai pezzi e sotto. Nella tela da comprare sono gi\u{E0} contate.";
    let joined = "Se una striscia in sbieco non ci sta intera, tagliala in due o tre parti: aggiungi \
                  2 cm alla lunghezza per ogni giunta";
    assert!(dress.contains(after) && dress.contains(joined), "{dress}");
    let skirt = cover(&mut load("gonna-ruota", 44), &[]);
    assert!(
        skirt.contains("Taglia questa striscia dopo i pezzi"),
        "{skirt}"
    );
    assert!(
        skirt.contains("pu\u{F2} andare per il lungo o di traverso."),
        "{skirt}"
    );
    assert!(!skirt.contains("giunta"), "{skirt}");
}

fn flounce(engine: &mut Engine, curve: CurveId, flounce: Option<FlounceSpec>) {
    let gesture = GestureId(2);
    engine.submit(Command::SetFlounce {
        curve,
        flounce,
        gesture,
    });
    engine.submit(Command::EndGesture { gesture });
    settle(engine);
}

/// The rings of a flounce are bought beside the strips of the other borders, and the border it is
/// on has no strip.
#[test]
fn a_flounce_is_counted_beside_the_strips() {
    let neckline = CurveId(0);
    let mut engine = load("abito", 44);
    let plain = length(&engine);
    let said = cover(&mut engine, &[]);
    assert!(said.contains("Scollo: una striscia"), "{said}");
    flounce(&mut engine, neckline, Some(FlounceSpec::FIRST));
    let long = length(&engine);
    assert!(long > plain, "{long}, {plain} without the flounce");
    let metres = format!("Ti serve {:.1} m di tela", fabric_steps(long) / 10.0).replace('.', ",");
    let said = cover(&mut engine, &[]);
    assert!(said.contains(&metres), "{metres}: {said}");
    assert!(!said.contains("Scollo: una striscia"), "{said}");
    assert!(
        said.contains("Giro manica: due strisce in sbieco"),
        "{said}"
    );
    flounce(&mut engine, neckline, None);
    assert_eq!(fabric_steps(length(&engine)), fabric_steps(plain));
}
