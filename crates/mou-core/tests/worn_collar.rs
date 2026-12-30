//! The data the renderer draws a shirt collar from (M10): `scene::worn_collar`, on the garment as it starts,
//! without a GPU; and how often the garment is built for it.

#![allow(clippy::cast_precision_loss)]

#[allow(dead_code)]
#[path = "common/collared.rs"]
mod collared;

use collared::NECK;
use glam::{Vec3, Vec4};
use mou_core::scene::worn_collar::{CollarPoint, GUIDE_MM, WAY_POINTS, WornCollars};
use mou_core::scene::{DrapeInput, DrapeScene};
use mou_core::{Command, Edit, EditLabel, Engine, GestureId};
use mou_pattern::collar::STAND_MM;
use mou_sim::cpu::Hinge;
use mou_sim::mesh::STEP_MM;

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

/// The collar of `camicetta` at `size` on the garment, with the neckline it is sewn to.
fn laid(size: u32) -> (DrapeScene, WornCollars, f64) {
    let mut engine = collared::load("camicetta", size);
    collared::put(&mut engine);
    let scene = worn(&engine);
    let out = scene.collars().clone();
    (scene, out, collared::held(&engine).sewn_mm)
}

fn place(scene: &DrapeScene, p: &CollarPoint) -> Vec3 {
    let at = &scene.garment().expect("ready").positions;
    let corner = |k: usize| Vec3::from_slice(&at[p.at[k] as usize][..3]) * p.share[k];
    corner(0) + corner(1) + corner(2)
}

/// The ring goes once round the neckline to the right from the centre front; every way starts on it
/// under its guide and goes down and out.
#[test]
fn the_collar_is_laid_on_the_neckline() {
    for size in SIZES {
        let (scene, worn, ring_mm) = laid(size);
        let [head] = worn.heads[..] else {
            panic!("one collar")
        };
        let ring: Vec<Vec3> = worn.points[..head.ring[1] as usize]
            .iter()
            .map(|p| place(&scene, p))
            .collect();
        let n = ring.len();
        let long: f32 = (0..n).map(|i| ring[i].distance(ring[(i + 1) % n])).sum();
        assert!(
            (f64::from(long) / ring_mm - 1.0).abs() < 0.03,
            "{size}: {long} of {ring_mm}"
        );
        // The wearer looks along +z, and her left is at +x: it goes there first.
        assert!(ring[0].x.abs() < 3.0 && ring[0].z > ring[n / 2].z, "{size}");
        assert!(ring[n / 4].x * ring[3 * n / 4].x < 0.0, "{size}");
        for p in &worn.points {
            let sum: f32 = p.share.iter().sum();
            assert!(
                (sum - 1.0).abs() < 1e-5 && p.share.iter().all(|&s| s >= -1e-6),
                "{p:?}"
            );
        }

        let guides = &worn.guides;
        assert_eq!(guides.len(), head.guides[1] as usize);
        assert_eq!(guides.len() % 2, 1, "one at the centre back");
        assert!(guides[0].ring.abs() < 1e-4);
        assert!(
            (guides[guides.len() - 1].ring - n as f32).abs() < 1e-3,
            "{size}"
        );
        for (k, g) in guides.iter().enumerate() {
            let way = &worn.points[g.way as usize..][..WAY_POINTS as usize];
            let way: Vec<Vec3> = way.iter().map(|p| place(&scene, p)).collect();
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let i = g.ring as usize;
            let foot = ring[i % n].lerp(ring[(i + 1) % n], g.ring.fract());
            assert!(
                foot.distance(way[0]) < 2.0,
                "{size}, {k}: {foot} {}",
                way[0]
            );
            assert!(way[WAY_POINTS as usize - 1].y < way[0].y, "{size}, {k}");
            assert!(g.deep_mm >= 44.9, "{size}, {k}");
        }
        for w in guides.windows(2) {
            assert!(w[0].ring < w[1].ring);
            assert!(f64::from(w[1].rest[0] - w[0].rest[0]) <= GUIDE_MM + 1e-3);
            // No line of the fall crosses the next on the garment.
            let end = |g: u32| place(&scene, &worn.points[(g + WAY_POINTS - 1) as usize]);
            assert!(end(w[0].way).distance(end(w[1].way)) > 1.0, "{size}: {w:?}");
        }
        // The two sides are mirror images but for the layers at the front.
        for (a, b) in guides.iter().zip(guides.iter().rev()) {
            assert!(
                (a.ring + b.ring - n as f32).abs() < 1e-2,
                "{size}: {a:?} {b:?}"
            );
            assert!((a.deep_mm - b.deep_mm).abs() < 1e-3);
        }
        assert_eq!((guides[0].base, guides[0].wide), (0.0, 4.0));
        let last = guides[guides.len() - 1];
        assert_eq!((last.base, last.wide), (1.0, 3.0));
    }
}

/// Both strips go from end to end in small steps, closed at each, and the stand is lower only at its
/// round corners.
#[test]
fn the_columns_of_the_collar() {
    let (_, worn, ring_mm) = laid(46);
    let (stand, fall) = worn.columns.split_at(worn.falls as usize);
    let head = worn.heads[0];
    assert!((f64::from(head.len_mm - 2.0 * head.lap_mm) - ring_mm).abs() < 1e-2);
    for strip in [stand, fall] {
        let n = strip.len();
        assert_eq!((strip[0].cap, strip[n - 1].cap), (-1.0, 1.0));
        assert!(
            strip
                .iter()
                .enumerate()
                .all(|(k, c)| (c.last == 1) == (k == n - 1))
        );
        for w in strip.windows(2) {
            let step = w[1].along_mm - w[0].along_mm;
            assert!((0.0..=4.01).contains(&step), "{w:?}");
            assert!(w[1].at >= w[0].at, "{w:?}");
        }
    }
    assert_eq!(stand[0].along_mm, 0.0);
    assert!((stand[stand.len() - 1].along_mm - head.len_mm).abs() < 1e-3);
    #[allow(clippy::cast_possible_truncation)]
    let tall = STAND_MM as f32;
    for c in stand {
        let from_end = c.along_mm.min(head.len_mm - c.along_mm);
        assert!(
            c.tall_mm <= tall && (from_end < head.lap_mm || tall - c.tall_mm < 1e-3),
            "{c:?}"
        );
    }
    // The end above is the right one.
    assert_eq!((stand[0].lift, stand[stand.len() - 1].lift), (0.0, 1.0));
}

/// Put on and taken off while the garment is worn, a collar has it built once: the cloth is where it was
/// and only its hinges change. How deep its fall is follows the slider, with nothing built.
#[test]
fn a_collar_builds_the_garment_once() {
    let mut engine = collared::load("camicetta", 44);
    engine.submit(Command::SetWorn { on: true });
    collared::settle(&mut engine);
    let drape = |engine: &Engine| {
        let drape = &engine.scene().drape;
        (drape.builds(), drape.collar_revision())
    };
    let (plain, bare) = (drape(&engine), engine.scene().drape.collars().clone());
    assert!(bare.heads.is_empty() && plain.1 == 0);
    collared::put(&mut engine);
    let on = drape(&engine);
    assert_eq!((on.0.0, on.1), (plain.0.0 + 1, 1));
    let first = engine.scene().drape.collars().clone();
    assert_eq!(first.heads.len(), 1);

    // Held, as a slider.
    let fall = |engine: &mut Engine, mm: f64, gesture: GestureId| {
        let (curve, mm) = (NECK, Some(mm));
        let edit = Edit::SetCollar { curve, mm };
        let done = engine.apply_line_edit(edit, Some(gesture), EditLabel::SetCollar);
        done.expect("within the limits");
        collared::settle(engine);
    };
    let gesture = GestureId(31);
    for (k, mm) in (2..).zip([50.0, 55.0, 60.0]) {
        fall(&mut engine, mm, gesture);
        assert_eq!(drape(&engine), (on.0, k), "{mm}");
        let guides = &engine.scene().drape.collars().guides;
        assert!(guides.iter().all(|g| f64::from(g.deep_mm) >= mm - 0.1));
    }
    // The same buffers, and nothing left of what was in them.
    fall(&mut engine, first_fall(&first), gesture);
    assert_eq!(drape(&engine).0, on.0);
    assert_eq!(*engine.scene().drape.collars(), first);
    engine.submit(Command::EndGesture { gesture });
    collared::settle(&mut engine);
    assert_eq!(drape(&engine).0, on.0);

    let gesture = GestureId(32);
    let (curve, on_it) = (NECK, false);
    engine.submit(Command::SetCollar {
        curve,
        on: on_it,
        gesture,
    });
    engine.submit(Command::EndGesture { gesture });
    collared::settle(&mut engine);
    assert_eq!(drape(&engine).0.0, on.0.0 + 1);
    assert_eq!(engine.scene().drape.collars().heads.len(), 0);
}

/// The fall at the centre back of the collar of the document, before it was changed, mm.
fn first_fall(worn: &WornCollars) -> f64 {
    let guides = &worn.guides;
    f64::from(guides[guides.len() / 2].deep_mm).round()
}

/// The stand is interfaced: the first row of the cloth sewn into it bends as a lap does, four times as
/// stiff as the cloth alone, where the bare edge was twice. Nothing else of the garment changes.
#[test]
fn a_collar_stiffens_the_neckline_alone() {
    let mut engine = collared::load("abito-chemisier", 44);
    let bare = worn(&engine);
    let bare = bare.garment().expect("ready");
    collared::put(&mut engine);
    let scene = worn(&engine);
    let own = scene.garment().expect("ready");
    assert!(own.same_but_stiffness(bare));
    let near_mm = 3.0 * STEP_MM;
    let ring: Vec<Vec3> = {
        let worn = scene.collars();
        let points = worn.points[..worn.heads[0].ring[1] as usize].iter();
        points.map(|p| place(&scene, p)).collect()
    };
    let (mut most, mut stiffer) = (0.0_f32, 0);
    for (a, b) in bare.hinges.iter().zip(&own.hinges) {
        if a.k.map(f32::to_bits) == b.k.map(f32::to_bits) {
            continue;
        }
        stiffer += 1;
        // The energy goes with the square of the weights.
        let long = |h: &Hinge| Vec4::from_array(h.k).length_squared();
        let times = long(b) / long(a);
        most = most.max(times);
        let at = Vec3::from_slice(&own.positions[a.v[0] as usize][..3]);
        let far = ring.iter().map(|p| p.distance(at)).fold(f32::MAX, f32::min);
        assert!(f64::from(far) < near_mm, "{far} mm from the neckline");
        assert!(times > 1.0, "{a:?} {b:?}");
    }
    println!("{stiffer} hinges, {most} times at the most");
    // A hinge has the mean of its two ends, and only one of them is on the neckline.
    assert!(most > 1.5 && most <= 2.0, "{most}");
}
