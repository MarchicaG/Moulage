//! The data the renderer draws the cuffs from (M10): those of `scene::worn_band`, on the garment as it
//! starts, without a GPU; and how often the garment is built for them.

#![allow(clippy::cast_precision_loss)]

#[allow(dead_code)]
#[path = "common/cuffed.rs"]
mod cuffed;

use cuffed::{LONG, LONG_GATHERED, SHIRT, Sleeved};
use glam::Vec3;
use mou_core::scene::worn_band::{BandColumn, FINE_MM};
use mou_core::scene::{DrapeInput, DrapeScene};
use mou_core::{Command, Engine, GestureId};

const SIZES: [u32; 3] = [38, 46, 54];

fn worn(engine: &Engine) -> DrapeScene {
    let mut scene = DrapeScene::new();
    scene.update(&DrapeInput {
        body: &engine.scene().body,
        pattern: &engine.scene().pattern,
        on: true,
        curves_done: true,
        clock: None,
        hold: false,
    });
    assert!(scene.garment().is_some(), "{:?}", scene.status());
    scene
}

fn cuffs(garment: Sleeved, size: u32) -> DrapeScene {
    let mut engine = cuffed::load(garment, size);
    cuffed::cuff(&mut engine, garment.end, Some(60.0));
    worn(&engine)
}

/// Each sleeve has its cuff, the mirror image of the other: the ring first, that is only read, then the
/// strip in small steps along it.
#[test]
fn both_sleeves_have_their_cuff() {
    for garment in [SHIRT, LONG_GATHERED] {
        for size in SIZES {
            let what = format!("{} {size}", garment.name);
            let scene = cuffs(garment, size);
            let bands = scene.bands();
            let at = &scene.garment().expect("ready").positions;
            let place = |c: &BandColumn| {
                let [a, b] = c.at.map(|v| Vec3::from_slice(&at[v as usize][..3]));
                a.lerp(b, c.share)
            };
            let [own, twin] = bands.heads[..] else {
                panic!("{what}: a cuff for each sleeve")
            };
            let mut middles = Vec::new();
            for head in [own, twin] {
                assert_eq!((head.up, head.first), (0.0, head.columns[0]), "{what}");
                let all = &bands.columns[head.columns[0] as usize..][..head.columns[1] as usize];
                let (ring, strip) = all.split_at(head.ring as usize);
                for (k, c) in ring.iter().enumerate() {
                    assert_eq!(c.ring, k as f32, "{what}");
                }
                for w in strip.windows(2) {
                    let step = w[1].along - w[0].along;
                    assert!((0.0..=1.26 * FINE_MM).contains(&step), "{what}: {w:?}");
                    let on = (w[1].ring - w[0].ring).rem_euclid(head.ring as f32);
                    assert!(on < 1.01, "{what}: {w:?}");
                }
                let places: Vec<Vec3> = ring.iter().map(place).collect();
                let n = places.len();
                let middle = places.iter().sum::<Vec3>() / n as f32;
                // Twice the area, as the shader reckons it: away from the sleeve, down the arm.
                let area: Vec3 = (0..n)
                    .map(|i| (places[i] - middle).cross(places[(i + 1) % n] - middle))
                    .sum();
                assert!(area.y < 0.0 && area.x * middle.x > 0.0, "{what}: {area}");
                middles.push(middle);
            }
            let across = Vec3::new(-middles[0].x, middles[0].y, middles[0].z);
            assert!(across.distance(middles[1]) < 5.0, "{what}: {middles:?}");
            // One opens at the other end.
            assert_eq!(own.open, -twin.open, "{what}");
            assert_eq!(own.open != 0.0, garment.gathered, "{what}");
            assert_eq!(own.button >= 0.0, garment.gathered, "{what}");
        }
    }
}

/// Put on and taken off while the garment is worn, a cuff has it built once, although the end of the
/// sleeve moves too. Its height follows the slider still held with nothing built; let go, the line
/// goes where the height puts it and the garment is built once more. At the same height, never.
#[test]
fn a_cuff_builds_the_garment_once() {
    for garment in [SHIRT, LONG, LONG_GATHERED] {
        let name = garment.name;
        let mut engine = cuffed::load(garment, 44);
        engine.submit(Command::SetWorn { on: true });
        cuffed::settle(&mut engine);
        let builds = |engine: &Engine| engine.scene().drape.builds();
        let heights = |engine: &Engine| -> Vec<f32> {
            let heads = &engine.scene().drape.bands().heads;
            heads.iter().map(|h| h.height_mm).collect()
        };
        let set = |engine: &mut Engine, mm: Option<f32>, gesture, end: bool| {
            let (curve, mm) = (garment.end, mm.map(f64::from));
            let gesture = GestureId(gesture);
            engine.submit(Command::SetCuff { curve, mm, gesture });
            if end {
                engine.submit(Command::EndGesture { gesture });
            }
            cuffed::settle(engine);
        };
        let plain = builds(&engine);
        set(&mut engine, Some(40.0), 30, true);
        let on = builds(&engine);
        assert_eq!(on.0, plain.0 + 1, "{name}");
        assert_eq!(heights(&engine), [40.0; 2]);

        for mm in [45.0, 55.0, 50.0] {
            set(&mut engine, Some(mm), 31, false);
            assert_eq!(builds(&engine), on, "{name} {mm}");
            assert_eq!(heights(&engine), [mm; 2]);
        }
        set(&mut engine, Some(50.0), 31, true);
        let after = builds(&engine);
        assert_eq!(after.0, on.0 + 1, "{name}");

        for (mm, end) in [(70.0, false), (50.0, true)] {
            set(&mut engine, Some(mm), 32, end);
            assert_eq!(builds(&engine), after, "{name} {mm}");
        }

        set(&mut engine, None, 33, true);
        assert_eq!(builds(&engine).0, after.0 + 1, "{name}");
        assert_eq!(heights(&engine).len(), 0);
    }
}
