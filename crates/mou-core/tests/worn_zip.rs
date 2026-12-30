//! Where the zips are on the garment as worn (M8-T12, `scene::worn_zip`): the data the renderer
//! draws them from, on the golden garments at size 44.

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use mou_core::scene::worn_buttons::WornButtons;
use mou_core::scene::worn_zip::{SLIDER, STOP, WornZips, ZIP_OPEN_MM, ZIP_REACH_MM, ZipPart};
use mou_core::scene::{DrapeInput, DrapeScene, DrapeStatus};
use mou_core::{Closure, ClosureFrom, ClosureKind, Command, CurveId, Edit, Engine};
use sim_garment::garment;

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
const GUIDATA: &str = include_str!("../../../tests/golden/gonna-guidata/project.json");
const GONNA: &str = include_str!("../../../tests/golden/gonna/project.json");
const MONOSPALLA: &str = include_str!("../../../tests/golden/abito-monospalla/project.json");
const PANTALONI: &str = include_str!("../../../tests/golden/pantaloni/project.json");

const FRONT: u32 = CurveId::CENTRE_FRONT.0;

fn set(engine: &mut Engine, curve: u32, closure: Option<(ClosureFrom, Option<f64>)>) {
    engine.submit(Command::Edit {
        edit: Edit::SetClosure {
            curve: CurveId(curve),
            closure: closure.map(|(from, mm)| Closure {
                from,
                mm,
                kind: ClosureKind::Zip,
            }),
        },
        gesture: None,
    });
    engine.settle();
}

fn update(scene: &mut DrapeScene, engine: &Engine) {
    scene.update(&DrapeInput {
        body: &engine.scene().body,
        pattern: &engine.scene().pattern,
        on: true,
        curves_done: true,
        clock: None,
        hold: false,
    });
    assert_eq!(scene.status(), DrapeStatus::Ready);
}

fn worn(engine: &Engine) -> DrapeScene {
    let mut scene = DrapeScene::new();
    update(&mut scene, engine);
    scene
}

/// The length along the zip a vertex says, whichever ends are open.
fn total(v: [f32; 4]) -> f32 {
    let whole = |x: f32| {
        if x > ZIP_OPEN_MM / 2.0 {
            x - ZIP_OPEN_MM
        } else {
            x
        }
    };
    whole(v[1]) + whole(v[2])
}

/// The vertices on the line of a zip.
fn on_line(zips: &WornZips) -> impl Iterator<Item = (usize, [f32; 4])> + '_ {
    let near = |v: &[f32; 4]| v[0] > ZIP_REACH_MM - 1e-3;
    zips.vertices
        .iter()
        .copied()
        .enumerate()
        .filter(move |(_, v)| near(v))
}

/// The slider and the stop, one of each.
fn slider_and_stop(zips: &WornZips) -> (ZipPart, ZipPart) {
    assert_eq!(zips.parts.len(), 2, "one zip: {:?}", zips.parts);
    assert_eq!((zips.parts[0].kind, zips.parts[1].kind), (SLIDER, STOP));
    (zips.parts[0], zips.parts[1])
}

/// Where a part is on each side of the zip, as the garment is posed.
fn sides(scene: &DrapeScene, part: &ZipPart) -> [[f32; 3]; 2] {
    let at = &scene.garment().expect("ready").positions;
    [0, 1].map(|k| {
        let [a, b] = [part.at[2 * k], part.at[2 * k + 1]].map(|v| at[v as usize]);
        [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * part.share[k])
    })
}

/// The opening found by itself (D116), which is in no document: down the centre back of the
/// dress from the neckline, the bodice and the skirt one zip as long as the cover says.
#[test]
fn the_opening_found_by_itself_is_a_zip_down_the_back() {
    let engine = garment(ABITO, 44);
    let scene = worn(&engine);
    let zips = scene.zips();
    assert_eq!(zips.vertices.len(), scene.garment().unwrap().vertex_count());
    let said = engine.scene().pattern.openings()[0].total_mm;
    let mut seen = [0; 2];
    for (_, v) in on_line(zips) {
        assert!((f64::from(total(v)) - said).abs() < 0.1, "{v:?}, {said} mm");
        assert!(v[1] > ZIP_OPEN_MM - 1.0, "open at the neckline: {v:?}");
        seen[usize::from(v[3] > 0.0)] += 1;
    }
    assert!(seen[0] > 20 && seen[0] == seen[1], "both sides: {seen:?}");
    let (slider, stop) = slider_and_stop(zips);
    let (top, bottom) = (sides(&scene, &slider), sides(&scene, &stop));
    for [left, right] in [top, bottom] {
        assert!(
            (left[0] + right[0]).abs() < 0.01,
            "mirrored: {left:?}, {right:?}"
        );
        assert!(left[2] < 0.0 && right[2] < 0.0, "at the back");
    }
    assert!(
        top[0][1] > bottom[0][1] + 300.0,
        "the slider is at the neckline"
    );
}

/// With the mirror on, or on a mirrored pair, only the left side of the wearer has the zip.
#[test]
fn a_side_that_is_there_twice_has_its_zip_on_the_left() {
    for (name, json, side) in [("guidata", GUIDATA, 2), ("pantaloni", PANTALONI, 2)] {
        let mut engine = garment(json, 44);
        set(&mut engine, side, Some((ClosureFrom::Start, Some(150.0))));
        let scene = worn(&engine);
        let at = &scene.garment().unwrap().positions;
        let mut count = 0;
        for (v, zip) in on_line(scene.zips()) {
            // The left of the wearer, who looks towards +z, is +x.
            assert!(at[v][0] > 0.0, "{name}: {:?}", at[v]);
            assert!((total(zip) - 150.0).abs() < 0.1, "{name}: {zip:?}");
            count += 1;
        }
        assert!(count > 10, "{name}: {count}");
        slider_and_stop(scene.zips());
    }
}

/// Two lines that share a node are one zip: one slider, one stop, the place along it going on
/// from one to the other.
#[test]
fn a_zip_on_two_lines_has_one_slider() {
    let mut engine = garment(MONOSPALLA, 44);
    set(&mut engine, 2, Some((ClosureFrom::Start, None)));
    set(&mut engine, 14, Some((ClosureFrom::Start, Some(150.0))));
    let set = engine.scene().pattern.closures();
    assert_eq!(set.closures[0].group, set.closures[1].group);
    let whole = set.closures[0].total_mm;
    let scene = worn(&engine);
    let (slider, stop) = slider_and_stop(scene.zips());
    let (top, bottom) = (sides(&scene, &slider)[0], sides(&scene, &stop)[0]);
    assert!(
        f64::from(top[1] - bottom[1]) > 0.8 * whole,
        "{top:?}, {bottom:?}"
    );
    let mut places: Vec<f32> = on_line(scene.zips())
        .map(|(_, v)| {
            assert!((f64::from(total(v)) - whole).abs() < 0.1, "{v:?}");
            v[1] - ZIP_OPEN_MM
        })
        .filter(|&z| f64::from(z) < whole)
        .collect();
    places.sort_by(f32::total_cmp);
    assert!(places[0].abs() < 0.1, "{}", places[0]);
    for pair in places.windows(2) {
        assert!(pair[1] - pair[0] < 25.0, "a gap: {pair:?}");
    }
}

/// A zip that opens at the hem has its slider there: closed, it is at the open end.
#[test]
fn a_zip_from_below_has_its_slider_at_the_hem() {
    let mut engine = garment(GONNA, 44);
    let line = 4;
    let ends = [ClosureFrom::Start, ClosureFrom::End].map(|from| {
        set(&mut engine, line, Some((from, Some(120.0))));
        let c = engine.scene().pattern.closures().closures[0];
        assert_eq!(c.reaches, [true, false], "{c:?}");
        let scene = worn(&engine);
        let (slider, stop) = slider_and_stop(scene.zips());
        (sides(&scene, &slider)[0][1], sides(&scene, &stop)[0][1])
    });
    let falls = ends.map(|(slider, stop)| slider - stop);
    assert!(
        falls[0] * falls[1] < 0.0,
        "one from the waist, one from the hem: {ends:?}"
    );
}

/// A zip moved on the same garment is another zip on the same garment: nothing falls again.
/// Taken away, what was there is back to the bit.
#[test]
fn a_zip_moves_without_a_new_garment() {
    let mut engine = garment(PANTALONI, 44);
    let mut scene = worn(&engine);
    let (revision, zips) = (scene.revision(), scene.zip_revision());
    let first = scene.zips().clone();
    set(&mut engine, FRONT, Some((ClosureFrom::Start, Some(160.0))));
    update(&mut scene, &engine);
    assert_eq!(scene.revision(), revision, "the garment is the same");
    assert_eq!(scene.zip_revision(), zips + 1);
    assert_ne!(*scene.zips(), first, "from the back to the front");
    assert_eq!(*scene.zips(), *worn(&engine).zips(), "as a new scene");
    set(&mut engine, FRONT, None);
    update(&mut scene, &engine);
    assert_eq!(scene.revision(), revision);
    assert_eq!(*scene.zips(), first);
}

/// A garment with no opening has no data and no solids: it is drawn as it always was.
#[test]
fn no_opening_no_zip() {
    let engine = garment(MONOSPALLA, 44);
    let scene = worn(&engine);
    assert_eq!(*scene.zips(), WornZips::default());
    assert_eq!(scene.zip_revision(), 0);
}

/// Under a fly the zip is not drawn and the topstitching is, on the right of the wearer, as long as
/// the paper says; the garment is the same to the bit, as stiff there as beside the zip.
#[test]
fn a_fly_covers_its_zip_on_the_same_garment() {
    let close = |engine: &mut Engine, kind| {
        engine.submit(Command::Edit {
            edit: Edit::SetClosure {
                curve: CurveId::CENTRE_FRONT,
                closure: Some(Closure {
                    from: ClosureFrom::Start,
                    mm: Some(150.0),
                    kind,
                }),
            },
            gesture: None,
        });
        engine.settle();
    };
    for size in [38, 44, 54] {
        let mut engine = garment(PANTALONI, size);
        close(&mut engine, ClosureKind::Zip);
        let mut scene = worn(&engine);
        let (zips, garment) = (scene.zips().clone(), scene.garment().cloned());
        let seen = (scene.revision(), scene.wakes(), scene.button_revision());
        assert_eq!(zips.parts.len(), 2, "{size}: a slider and a stop");
        assert_eq!(*scene.buttons(), WornButtons::default(), "{size}");
        close(&mut engine, ClosureKind::Fly);
        let flies = engine.scene().pattern.flies();
        assert_eq!(flies.held().count(), 1, "{size}: {:?}", flies.flies());
        update(&mut scene, &engine);
        let now = (scene.revision(), scene.wakes(), scene.button_revision());
        assert_eq!(now, (seen.0, seen.1, seen.2 + 1), "{size}");
        assert_eq!(scene.garment().cloned(), garment, "{size}");
        assert_eq!(*scene.zips(), WornZips::default(), "{size}");

        let own = scene.buttons();
        assert_eq!(own.buttons.len(), 0);
        let at = &scene.garment().unwrap().positions;
        let mut long = 0.0_f32;
        for v in &own.vertices {
            assert!((v.share.iter().sum::<f32>() - 1.0).abs() < 1e-4);
            assert!(v.share.iter().all(|&s| s > -0.5), "{size}: {v:?}");
            let x: f32 =
                v.at.iter()
                    .zip(v.share)
                    .map(|(&i, s)| at[i as usize][0] * s)
                    .sum();
            // The end of the row is on the centre, and it is a few millimetres wide.
            assert!(x < 4.0, "{size}: {x}, the left of the wearer");
            long = long.max(v.on[1]);
        }
        let line = &engine.scene().pattern.flies().flies()[0].stitch;
        let drawn: f64 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
        assert!(
            drawn > 150.0 && (f64::from(long) - drawn).abs() < 0.01,
            "{size}"
        );
        close(&mut engine, ClosureKind::Zip);
        update(&mut scene, &engine);
        assert_eq!((scene.revision(), scene.zips()), (seen.0, &zips), "{size}");
        assert_eq!(*scene.buttons(), WornButtons::default(), "{size}");
    }
}
