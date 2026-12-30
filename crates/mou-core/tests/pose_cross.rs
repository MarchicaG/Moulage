//! Whether a garment starts across itself is counted between its pieces when every piece is
//! clear of itself (`DrapeScene::pose_counted_between`), and the answer is the one of the
//! count of every pair of triangles (`mou_sim::cross::crossings`): the thirteen golden
//! garments at the nine sizes, built by the scene as the product builds them.
//!
//! The count between the pieces is a shorter way to the same number, not another rule: what
//! it skips is proved not to cross (`DrapeScene::groups`), and here it is compared.

use mou_core::scene::{DrapeInput, DrapeScene, DrapeStatus};
use mou_core::{ClosureFrom, Command, CurveId, Edit, Engine, GestureId, Mode, Slit};
use mou_sim::cross::{CrossWork, crossings, weld_classes};

const GARMENTS: [(&str, &str); 13] = [
    (
        "abito",
        include_str!("../../../tests/golden/abito/project.json"),
    ),
    (
        "abito-lungo",
        include_str!("../../../tests/golden/abito-lungo/project.json"),
    ),
    (
        "abito-monospalla",
        include_str!("../../../tests/golden/abito-monospalla/project.json"),
    ),
    (
        "corpetto",
        include_str!("../../../tests/golden/corpetto/project.json"),
    ),
    (
        "corpetto-manica",
        include_str!("../../../tests/golden/corpetto-manica/project.json"),
    ),
    (
        "corpetto-manica-lunga",
        include_str!("../../../tests/golden/corpetto-manica-lunga/project.json"),
    ),
    (
        "corpetto-piega",
        include_str!("../../../tests/golden/corpetto-piega/project.json"),
    ),
    (
        "gonna",
        include_str!("../../../tests/golden/gonna/project.json"),
    ),
    (
        "gonna-guidata",
        include_str!("../../../tests/golden/gonna-guidata/project.json"),
    ),
    (
        "gonna-piega",
        include_str!("../../../tests/golden/gonna-piega/project.json"),
    ),
    (
        "gonna-ruota",
        include_str!("../../../tests/golden/gonna-ruota/project.json"),
    ),
    (
        "pantaloni",
        include_str!("../../../tests/golden/pantaloni/project.json"),
    ),
    (
        "tuta",
        include_str!("../../../tests/golden/tuta/project.json"),
    ),
];

/// Whether a pose crosses itself as the scene says, whether that was counted between the
/// pieces, and the pairs of the count of every pair.
type Count = (bool, bool, u32);

/// The garment of `json` at `size`, built in one go: whether its pose crosses itself as the
/// scene says, whether that was counted between the pieces, and the pairs of the count of
/// every pair. `None` if the garment cannot be worn.
fn posed(json: &str, size: u32) -> Option<Count> {
    posed_with(json, size, None).map(|(count, _)| count)
}

/// The same with 200 mm of slit from the hem along the line `slit`, and where the garment
/// starts.
fn posed_with(json: &str, size: u32, slit: Option<CurveId>) -> Option<(Count, Vec<[f32; 4]>)> {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(9000),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    if let Some(curve) = slit {
        let slit = Some(Slit {
            from: ClosureFrom::End,
            mm: SLIT_MM,
        });
        engine.submit(Command::Edit {
            edit: Edit::SetSlit { curve, slit },
            gesture: None,
        });
    }
    engine.settle();
    let mut scene = DrapeScene::new();
    scene.update(&DrapeInput {
        body: &engine.scene().body,
        pattern: &engine.scene().pattern,
        on: true,
        curves_done: true,
        clock: None,
        hold: false,
    });
    if scene.status() != DrapeStatus::Ready {
        return None;
    }
    let garment = scene.garment()?;
    let mut weld = Vec::new();
    weld_classes(garment.vertex_count(), &garment.links, &mut weld);
    let every = crossings(
        &garment.positions,
        &garment.indices,
        &weld,
        &mut CrossWork::new(),
    );
    let count = (
        scene.pose_crosses(),
        scene.pose_counted_between(),
        every.pairs,
    );
    Some((count, garment.positions.clone()))
}

/// The slit of the cases below, mm from the hem: that of `slit_worn.rs`.
const SLIT_MM: f64 = 200.0;

#[test]
fn between_the_pieces_the_pose_crosses_as_every_pair_says() {
    let (mut worn, mut between, mut across) = (0, 0, 0);
    for (name, json) in GARMENTS {
        for size in (38..=54).step_by(2) {
            let Some((crosses, short, pairs)) = posed(json, size) else {
                println!("{name} {size}: not worn");
                continue;
            };
            println!(
                "{name} {size}: {pairs} pairs cross, counted {}",
                if short {
                    "between the pieces"
                } else {
                    "pair by pair"
                }
            );
            assert_eq!(crosses, pairs > 0, "{name} {size}");
            worn += 1;
            between += u32::from(short);
            across += u32::from(pairs > 0);
        }
    }
    println!(
        "{worn} garments worn, {between} counted between the pieces, {across} across themselves"
    );
    // Not a test of nothing: the garments are worn, and most are counted the short way.
    assert_eq!(worn, 117);
    assert!(2 * between > worn, "{between} of {worn}");
}

/// The dress of the benchmark (`scene/drape_build_abito`) is counted between its pieces.
#[test]
fn the_dress_is_counted_between_its_pieces() {
    let (_, json) = GARMENTS[0];
    assert_eq!(posed(json, 44), Some((false, true, 0)));
}

/// A slit moves its two edges apart after the pieces are posed and counted: the triangles
/// it moved are compared with every other, and the answer is still that of every pair. The
/// garments and the lines of `slit_worn.rs`.
#[test]
fn a_slit_opened_after_the_pose_is_counted_too() {
    for (name, curve) in [
        ("gonna-guidata", CurveId::CENTRE_BACK),
        ("gonna-piega", CurveId::CENTRE_BACK),
        ("abito", CurveId(14)),
    ] {
        let json = GARMENTS.iter().find(|g| g.0 == name).expect("golden").1;
        for size in [38, 44, 54] {
            let (whole, closed) = posed_with(json, size, None).expect("worn");
            let ((crosses, short, pairs), open) =
                posed_with(json, size, Some(curve)).expect("worn with a slit");
            let bits = |p: &[f32; 4]| p.map(f32::to_bits);
            let moved = closed.iter().zip(&open);
            let moved = moved.filter(|(a, b)| bits(a) != bits(b)).count();
            println!("{name} {size}: {pairs} pairs cross with the slit, {moved} vertices moved");
            assert_eq!(crosses, pairs > 0, "{name} {size}");
            // The premise: the slit is there and has moved the pose, and the count is
            // still the short one.
            assert_eq!(closed.len(), open.len(), "{name} {size}");
            assert!(moved > 0, "{name} {size}: the slit moved nothing");
            assert!(short && whole.1, "{name} {size}");
        }
    }
}
