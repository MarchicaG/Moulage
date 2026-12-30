//! Where the waistbands are on the garment as worn (M8-T17, `scene::worn_band`): the data the
//! renderer draws them from, on the golden garments.
#![allow(clippy::float_cmp)] // values that are the same or are not

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use glam::Vec3;
use mou_core::scene::trim::{EDGE, HEM, SEAM_A, SEAM_B, stiffness};
use mou_core::scene::worn_band::{BandColumn, WornBands};
use mou_core::scene::{DrapeInput, DrapeScene, DrapeStatus};
use mou_core::{Closure, ClosureFrom, ClosureKind, Command, CurveId, Edit, Engine, GestureId};
use sim_garment::garment;

const GUIDATA: &str = include_str!("../../../tests/golden/gonna-guidata/project.json");
const PIEGA: &str = include_str!("../../../tests/golden/gonna-piega/project.json");
const RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");
const PANTALONI: &str = include_str!("../../../tests/golden/pantaloni/project.json");

const WAIST: CurveId = CurveId(0);
const SKIRT_HEM: CurveId = CurveId(1);

fn edit(engine: &mut Engine, edit: Edit, gesture: Option<GestureId>) {
    engine.submit(Command::Edit { edit, gesture });
    engine.settle();
}

fn band(engine: &mut Engine, curve: CurveId, mm: Option<f64>) {
    edit(engine, Edit::SetBand { curve, mm }, None);
}

fn update(scene: &mut DrapeScene, engine: &Engine, hold: bool) {
    scene.update(&DrapeInput {
        body: &engine.scene().body,
        pattern: &engine.scene().pattern,
        on: true,
        curves_done: true,
        clock: None,
        hold,
    });
    assert_eq!(scene.status(), DrapeStatus::Ready);
}

fn worn(engine: &Engine) -> DrapeScene {
    let mut scene = DrapeScene::new();
    update(&mut scene, engine, false);
    scene
}

fn place(scene: &DrapeScene, c: &BandColumn) -> Vec3 {
    let at = &scene.garment().expect("ready").positions;
    let [a, b] = c.at.map(|v| Vec3::from_slice(&at[v as usize][..3]));
    a.lerp(b, c.share)
}

/// The ring goes round the waist once, to the right as seen from outside, every column on the
/// border and where the length of the waist says; the two sides of every seam in one column.
#[test]
fn the_band_goes_round_the_border() {
    for (name, json) in [
        ("guidata", GUIDATA),
        ("piega", PIEGA),
        ("ruota", RUOTA),
        ("pantaloni", PANTALONI),
    ] {
        for size in [38, 44, 54] {
            let what = format!("{name} {size}");
            let mut engine = garment(json, size);
            band(&mut engine, WAIST, Some(40.0));
            let scene = worn(&engine);
            let cut = &engine.scene().pattern.bands().bands()[0];
            let (length, overlap) = (cut.piece.ring_mm, cut.piece.overlap_mm);
            assert!(overlap > 0.0, "{what}: it opens at the back");
            let worn = scene.bands();
            assert_eq!(worn.heads.len(), 1, "{what}");
            let head = worn.heads[0];
            assert_eq!(
                head.columns,
                [0, u32::try_from(worn.columns.len()).unwrap()]
            );
            assert_eq!(
                (head.up.to_bits(), head.height_mm),
                (1.0_f32.to_bits(), 40.0)
            );
            let ring = &worn.columns[head.first as usize..][..head.ring as usize];
            let last = &worn.columns[(head.first + head.ring) as usize];
            assert!((f64::from(last.along) - length).abs() < 0.01, "{what}");
            assert_eq!(
                (last.at, last.ring),
                (ring[0].at, 0.0),
                "{what}: once round"
            );
            // It starts at the centre back.
            let start = place(&scene, &ring[0]);
            assert!(start.x.abs() < 3.0 && start.z < 0.0, "{what}: {start}");
            let mut turned = 0.0;
            let (mut worst, mut apart) = (0.0_f32, 0.0_f32);
            for (k, c) in ring.iter().enumerate() {
                let next = &worn.columns[head.first as usize + k + 1];
                let [a, b] = [c, next].map(|c| place(&scene, c));
                let step = next.along - c.along;
                assert!(step > 0.1 && step < 20.0, "{what}: {step}");
                worst = worst.max(((b - a).length() - step).abs() / step);
                turned += (a.z * b.x - a.x * b.z).atan2(a.x * b.x + a.z * b.z);
                let pair = c.at.map(|v| {
                    Vec3::from_slice(&scene.garment().expect("ready").positions[v as usize][..3])
                });
                apart = apart.max(pair[0].distance(pair[1]));
            }
            // From the back to the left of the wearer... to the right of who looks at her.
            assert!(
                (turned - std::f32::consts::TAU).abs() < 0.1,
                "{what}: {turned}"
            );
            assert!(worst < 0.25, "{what}: a step off by {worst}");
            assert!(apart < 3.0, "{what}: two sides {apart} mm apart");
            // Two layers over the overlap, and a button on it.
            for c in &worn.columns {
                let lies = f64::from(c.along) <= overlap;
                assert!(
                    !lies || c.lift.to_bits() == 1.0_f32.to_bits(),
                    "{what}: {c:?}"
                );
                assert!(
                    f64::from(c.along) < overlap + 12.0 || c.lift == 0.0,
                    "{what}"
                );
            }
            assert!(head.button > 0.0 && head.open > 0.5, "{what}");
            let end = worn.columns.last().unwrap();
            assert!(f64::from(end.along) >= length + overlap - 0.01, "{what}");
            assert_eq!((worn.columns[0].cap, end.cap), (-1.0, 1.0), "{what}");
        }
    }
}

/// At a buttoned centre the band goes past it at both ends as the laps do: it starts `e` before
/// the centre and ends `e` beyond, two layers over the `2e` between; its button is 20 mm from the
/// end above, which is that of the right half of the wearer in front and behind.
#[test]
fn the_band_goes_past_a_buttoned_centre() {
    let (front, back) = (CurveId::CENTRE_FRONT, CurveId::CENTRE_BACK);
    for (curve, size, mm) in [
        (front, 38, 12),
        (front, 44, 18),
        (front, 54, 30),
        (back, 44, 12),
        (back, 44, 30),
    ] {
        let what = format!("{curve:?} {size} {mm}");
        let mut engine = garment(GUIDATA, size);
        band(&mut engine, WAIST, Some(40.0));
        engine.submit(Command::SetButtons {
            curve,
            mm: Some(mm),
            gesture: GestureId(3),
        });
        engine.settle();
        let cut = &engine.scene().pattern.bands().bands()[0].piece;
        let (e, length) = (cut.lap_mm, cut.ring_mm);
        assert!((e - f64::from(mm).max(15.0)).abs() < 1e-9, "{what}");
        let scene = worn(&engine);
        let bands = scene.bands();
        let head = bands.heads[0];
        let ring = &bands.columns[head.first as usize..][..head.ring as usize];
        let whole = &bands.columns[1..bands.columns.len() - 1];
        let ends = [whole[0].along, whole[whole.len() - 1].along].map(f64::from);
        assert!(ends[0].abs() < 1e-6, "{what}: {ends:?}");
        assert!((ends[1] - length - 2.0 * e).abs() < 1e-2, "{what}");
        assert!((f64::from(ring[0].along) - e).abs() < 1e-3, "{what}");
        let start = place(&scene, &ring[0]);
        assert!(start.x.abs() < 3.0, "{what}: {start}");
        assert!((start.z > 0.0) == (curve == front), "{what}: {start}");
        assert!(whole.windows(2).all(|w| w[1].along > w[0].along), "{what}");
        // Where a fraction of the ring is.
        let at = |column: f32| {
            let i = column.floor();
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let i0 = i as usize;
            let [a, b] = [i0, (i0 + 1) % ring.len()].map(|k| place(&scene, &ring[k]));
            a.lerp(b, column - i)
        };
        for (c, side) in [(whole[0], -1.0), (whole[whole.len() - 1], 1.0)] {
            // To the right seen from outside: the first end is at the left.
            let right = if curve == front { 1.0 } else { -1.0 };
            let off = f64::from((at(c.ring).x - start.x) * side * right);
            assert!((off - e).abs() < 0.12 * e + 0.5, "{what}: {off} for {e}");
        }
        let above = if curve == front { ends[1] } else { 0.0 };
        for c in whole {
            let from_end = (f64::from(c.along) - above).abs();
            assert!(from_end > 2.0 * e + 1e-2 || c.lift > 0.999, "{what}: {c:?}");
            assert!(from_end < 2.0 * e + 12.0 || c.lift == 0.0, "{what}: {c:?}");
        }
        assert_eq!(head.open, if curve == front { -1.0 } else { 1.0 });
        // 20 mm from the end above, that is `e` past the centre on the left of the wearer.
        let button = f64::from(at(head.button).x - start.x);
        assert!((button - (e - 20.0)).abs() < 1.5, "{what}: {button}");
    }
}

/// The band starts where the zip of the user opens.
#[test]
fn the_band_opens_at_the_zip() {
    let mut engine = garment(PANTALONI, 44);
    let zip = Closure {
        from: ClosureFrom::Start,
        mm: Some(160.0),
        kind: ClosureKind::Zip,
    };
    let closure = Edit::SetClosure {
        curve: CurveId::CENTRE_FRONT,
        closure: Some(zip),
    };
    edit(&mut engine, closure, None);
    band(&mut engine, WAIST, Some(40.0));
    let scene = worn(&engine);
    let head = scene.bands().heads[0];
    let start = place(&scene, &scene.bands().columns[head.first as usize]);
    assert!(start.x.abs() < 3.0 && start.z > 0.0, "{start}");
}

/// A band on the hem of a skirt hangs from it: the garment is above. Closed, its seam is told
/// and it has neither a second layer nor a button.
#[test]
fn a_band_under_the_garment_hangs() {
    let mut engine = garment(RUOTA, 44);
    band(&mut engine, SKIRT_HEM, Some(30.0));
    let cut = &engine.scene().pattern.bands().bands()[0];
    assert_eq!((cut.problem, cut.piece.overlap_mm), (None, 0.0));
    let scene = worn(&engine);
    let bands = scene.bands();
    let head = bands.heads[0];
    assert!(head.up < 0.0 && head.button < 0.0 && head.open == 0.0);
    assert_eq!(head.columns[1], head.ring + 1);
    assert!(bands.columns.iter().all(|c| c.lift == 0.0 && c.cap == 0.0));
    let (first, last) = (&bands.columns[0], bands.columns.last().unwrap());
    assert_eq!((first.joint, last.joint), (64.0, 64.0));
    // As long as the hem of a wheel is, it is in more than one part.
    let seams = bands.columns.iter().filter(|c| c.joint == 64.0).count();
    assert_eq!(seams, cut.piece.parts.len() + 1);
}

/// The band put on, dragged to another height and taken off: the garment never changes, and
/// while the height is dragged it stays ready. Without a band all is as before, to the bit.
#[test]
fn a_band_comes_and_goes_without_a_new_garment() {
    let mut engine = garment(PANTALONI, 44);
    let mut scene = worn(&engine);
    let before = (scene.revision(), scene.stiff_revision());
    let trim = scene.trim().to_vec();
    let closing = scene.closing().to_vec();
    assert_eq!(*scene.bands(), WornBands::default());
    assert_eq!(scene.band_revision(), 0);

    band(&mut engine, WAIST, Some(40.0));
    update(&mut scene, &engine, false);
    assert_eq!((scene.revision(), scene.stiff_revision()), before);
    assert_eq!(scene.closing(), closing);
    // The waist is no longer a finished edge, and bends as it did.
    let head = scene.bands().heads[0];
    let ring = &scene.bands().columns[head.first as usize..][..head.ring as usize];
    for v in ring.iter().flat_map(|c| c.at).map(|v| v as usize) {
        let [near, along] = scene.trim()[v];
        assert!(near[EDGE] < 63.0 && near[HEM] < 63.0, "{near:?}");
        assert!(
            [SEAM_A, SEAM_B]
                .iter()
                .any(|&k| near[k] > 63.99 && along[k] < 0.0)
        );
    }
    for (was, is) in trim.iter().zip(scene.trim()) {
        let [was, is] = [was, is].map(|t| stiffness(t, 0.0, 15.0));
        assert!((was - is).abs() < 1e-5, "{was} {is}");
    }

    let columns = scene.bands().columns.clone();
    let (builds, _) = scene.builds();
    let mut revision = scene.band_revision();
    for (step, mm) in (1..).zip([45.0, 60.0, 80.0, 20.0]) {
        let gesture = Some(GestureId(7));
        edit(
            &mut engine,
            Edit::SetBand {
                curve: WAIST,
                mm: Some(mm),
            },
            gesture,
        );
        update(&mut scene, &engine, true);
        assert_eq!(f64::from(scene.bands().heads[0].height_mm), mm);
        assert_eq!(scene.bands().columns, columns);
        revision += 1;
        assert_eq!(scene.band_revision(), revision, "step {step}");
    }
    engine.submit(Command::EndGesture {
        gesture: GestureId(7),
    });
    engine.settle();
    update(&mut scene, &engine, false);
    assert_eq!(scene.builds().0, builds, "another height builds nothing");
    assert_eq!((scene.revision(), scene.stiff_revision()), before);

    band(&mut engine, WAIST, None);
    update(&mut scene, &engine, false);
    assert_eq!((scene.revision(), scene.stiff_revision()), before);
    assert_eq!(*scene.bands(), WornBands::default());
    assert_eq!(scene.trim(), trim);
}

/// What is not the height of a band is of the garment: a longer hem builds it again, with
/// a band on.
#[test]
fn another_garment_with_a_band_is_built() {
    let mut engine = garment(PANTALONI, 44);
    band(&mut engine, WAIST, Some(40.0));
    let mut scene = worn(&engine);
    let (revision, builds) = (scene.revision(), scene.builds().0);
    let longer = Edit::SetCurveDrop {
        curve: SKIRT_HEM,
        mm: 40.0,
    };
    edit(&mut engine, longer, None);
    update(&mut scene, &engine, false);
    assert!(scene.revision() > revision && scene.builds().0 > builds);
    assert_eq!(*scene.bands(), *worn(&engine).bands());
}
