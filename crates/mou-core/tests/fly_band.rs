//! The waistband over a fly (M8, `docs/plans/M8-patta.md`, T3): its upper end is on the centre, the
//! other goes 45 mm past it, over the shield, on the left of the wearer.

#[path = "common/fly.rs"]
#[allow(dead_code)]
mod fly;

use fly::{SIZES, band, close, load, settle, view};
use glam::Vec3;
use mou_core::scene::fly::OVER_IS_WEARERS_RIGHT;
use mou_core::scene::{DrapeInput, DrapeScene, DrapeStatus};
use mou_core::{ClosureKind, Command, Engine};

fn made(engine: &Engine) -> [f64; 4] {
    let bands = engine.scene().pattern.bands().bands();
    assert_eq!((bands.len(), bands[0].problem), (1, None));
    let own = &bands[0].piece;
    let all = own.parts.iter().map(|p| p.len_mm).sum();
    [own.ring_mm, own.overlap_mm, own.lap_mm, all]
}

#[test]
fn the_waistband_covers_the_shield() {
    for size in SIZES {
        let mut engine = load("pantaloni", size);
        band(&mut engine);
        close(&mut engine, ClosureKind::Zip, 160.0);
        let zip = made(&engine);
        assert_eq!((zip[1], zip[2]), (30.0, 0.0), "{size}: that of a zip");
        close(&mut engine, ClosureKind::Fly, 160.0);
        let own = made(&engine);
        assert_eq!((own[0].to_bits(), own[1]), (zip[0].to_bits(), 45.0));
        // The left end of a band is on the left of the wearer at the centre front.
        let left = if OVER_IS_WEARERS_RIGHT { 45.0 } else { 0.0 };
        assert_eq!(own[2], left, "{size}");
        assert!((own[3] - own[0] - 45.0).abs() < 1e-6, "{size}: {own:?}");
        let shown = &view(&engine).bands[0];
        assert!((shown.overlap_mm - 45.0).abs() < 1e-6, "{size}");
        // The opening is marked where the garment starts.
        let first = engine.scene().pattern.bands().bands()[0].piece.notches[0];
        assert!((first.at_mm - left).abs() < 1e-6, "{size}: {first:?}");

        engine.submit(Command::Undo {});
        settle(&mut engine);
        assert_eq!(made(&engine), zip, "{size}: undone");
    }
}

/// A fly that is refused leaves the waistband of the zip.
#[test]
fn a_refused_fly_leaves_the_waistband() {
    let mut engine = load("tuta", 44);
    let before = view(&engine).bands.clone();
    close(&mut engine, ClosureKind::Fly, 160.0);
    assert_eq!(view(&engine).bands.len(), before.len());
    assert!(view(&engine).bands.iter().all(|b| b.overlap_mm <= 30.0));
}

/// On the body the end above is that of the wearer's right, which stops at the centre; the other
/// goes past it by 45 mm, to the right of the wearer (-x), under the first.
#[test]
fn worn_the_left_end_lies_under() {
    let mut engine = load("pantaloni", 44);
    band(&mut engine);
    close(&mut engine, ClosureKind::Fly, 160.0);
    let mut scene = DrapeScene::new();
    scene.update(&DrapeInput {
        body: &engine.scene().body,
        pattern: &engine.scene().pattern,
        on: true,
        curves_done: true,
        clock: None,
        hold: false,
    });
    assert_eq!(scene.status(), DrapeStatus::Ready);
    let worn = scene.bands();
    let head = worn.heads[0];
    assert!((head.open + 1.0).abs() < 1e-6, "the right end is above");
    let columns = &worn.columns[head.columns[0] as usize..][..head.columns[1] as usize];
    let at = &scene.garment().expect("ready").positions;
    let ring = &worn.columns[head.first as usize..][..head.ring as usize];
    let place = |k: usize| {
        let c = &ring[k % ring.len()];
        let [a, b] = c.at.map(|v| Vec3::from_slice(&at[v as usize][..3]));
        a.lerp(b, c.share)
    };
    // A column may be between two of the ring.
    let ends = [columns[0], columns[columns.len() - 1]].map(|c| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let k = c.ring.floor() as usize;
        place(k).lerp(place(k + 1), c.ring.fract())
    });
    assert!(ends.iter().all(|p| p.z > 0.0), "{ends:?}");
    assert!((-48.0..=-38.0).contains(&ends[0].x), "{ends:?}");
    assert!(ends[1].x.abs() < 3.0, "{ends:?}");
    let long = f64::from(columns[columns.len() - 1].along);
    assert!((long - made(&engine)[3]).abs() < 0.01, "{long}");
}
