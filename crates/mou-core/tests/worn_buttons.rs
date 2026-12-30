//! The buttoned centres on the garment as worn (M8, T7, `scene::worn_buttons`): the data the
//! renderer draws them from. That they are drawn there: `buttons_pixels.rs`.
#![allow(clippy::float_cmp)] // values that are the same or are not

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use glam::{Vec2, Vec3};
use mou_core::scene::trim::{SEAM_A, SEAM_B};
use mou_core::scene::worn_buttons::{LAP_LIFT_MM, RibbonVertex, WornButtons};
use mou_core::scene::{DrapeInput, DrapeScene, DrapeStatus};
use mou_core::{CentreKind, Command, CurveId, EdgeKey, Edit, Engine, GestureId};
use mou_pattern::lap::lap_mm;
use sim_garment::garment;

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
const GUIDATA: &str = include_str!("../../../tests/golden/gonna-guidata/project.json");
const FRONT: CurveId = CurveId::CENTRE_FRONT;
const BACK: CurveId = CurveId::CENTRE_BACK;

fn buttons(engine: &mut Engine, curve: CurveId, mm: Option<u8>) {
    engine.submit(Command::SetButtons {
        curve,
        mm,
        gesture: GestureId(1),
    });
    engine.settle();
}

/// The centre `curve` open on every piece along it.
fn open(engine: &mut Engine, curve: CurveId) {
    let pieces = &engine.scene().pattern.view().pieces;
    let along = |p: &&mou_core::PatternPieceView| p.edges.iter().any(|e| e.centre == Some(curve));
    let along: Vec<_> = pieces.iter().filter(along).map(|p| p.id).collect();
    for piece in along {
        engine.submit(Command::Edit {
            edit: Edit::SetEdgeCentre {
                edge: EdgeKey { piece, curve },
                kind: Some(CentreKind::Open),
            },
            gesture: None,
        });
    }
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

fn vertex(scene: &DrapeScene, v: u32) -> Vec3 {
    let at = &scene.garment().expect("ready").positions;
    Vec3::from_slice(&at[v as usize][..3])
}

fn on_cloth(scene: &DrapeScene, at: &[u32], share: &[f32]) -> Vec3 {
    let each = at.iter().zip(share).map(|(&v, &w)| vertex(scene, v) * w);
    each.sum()
}

/// Of the pieces with a lap that holds: which vertices are on the right of the wearer.
fn on_the_right(scene: &DrapeScene, v: &RibbonVertex) -> bool {
    on_cloth(scene, &v.at, &v.share).x < 0.0
}

#[test]
fn the_buttons_are_on_the_centre_and_the_lap_past_it() {
    for (name, json) in [("abito", ABITO), ("gonna-guidata", GUIDATA)] {
        for curve in [FRONT, BACK] {
            for (size, mm) in [(38, 12), (44, 18), (54, 25)] {
                let what = format!("{name} {curve:?} {size} {mm}");
                let mut engine = garment(json, size);
                buttons(&mut engine, curve, Some(mm));
                let laps = engine.scene().pattern.laps();
                assert!(laps.held().count() > 0, "{what}: {:?}", laps.laps());
                let count: usize = laps.held().map(|l| l.buttons.len()).sum();
                let holes: usize = laps.held().map(|l| l.holes.len()).sum();
                let scene = worn(&engine);
                let own = scene.buttons();
                assert_eq!((own.buttons.len(), holes), (count, count), "{what}");
                let ahead = if curve == FRONT { 1.0 } else { -1.0 };
                for b in &own.buttons {
                    assert_eq!(b.size_mm, f32::from(mm), "{what}");
                    assert!((b.share.iter().sum::<f32>() - 1.0).abs() < 1e-5);
                    let at = on_cloth(&scene, &b.at, &b.share);
                    assert!(at.x.abs() < 3.0 && at.z * ahead > 0.0, "{what}: {at}");
                    // The two halves are together there, and its upper side is up.
                    let [p, q, r, s] = b.at.map(|v| vertex(&scene, v));
                    assert!(p.distance(r) < 6.0 && q.distance(s) < 6.0, "{what}");
                    assert!(p.y > q.y && r.y > s.y, "{what}");
                }
                ribbons(&scene, own, f64::from(mm), &what);
            }
        }
    }
}

/// The buttonholes on the right of the wearer, the edge of the lap on the left, as far from the
/// centre as the paper says.
fn ribbons(scene: &DrapeScene, own: &WornButtons, mm: f64, what: &str) {
    let small = |n: usize| u32::try_from(n).expect("a few thousand");
    assert!(
        own.indices.iter().all(|&i| i < small(own.vertices.len())),
        "{what}"
    );
    let flat = &scene.garment().expect("ready").rest;
    for v in &own.vertices {
        // The weave goes on from that of the cloth it lies on.
        let each = v.at.iter().zip(v.share);
        let uv: Vec2 = each
            .map(|(&c, w)| Vec2::from(flat[c as usize].uv) * w)
            .sum();
        assert!(uv.distance(v.rest.into()) < 0.01, "{what}: {uv} {v:?}");
        assert!((v.share.iter().sum::<f32>() - 1.0).abs() < 1e-4, "{what}");
        assert!(v.share.iter().all(|&s| s > -0.35), "{what}: {v:?}");
    }
    let (holes, edges): (Vec<RibbonVertex>, Vec<RibbonVertex>) =
        own.vertices.iter().partition(|v| v.half_mm > 0.0);
    let half = holes[0].half_mm;
    assert!(
        (f64::from(half) - f64::midpoint(mm, 3.0)).abs() < 0.6,
        "{what}: {half}"
    );
    let inside = holes.iter().filter(|v| v.on[0] > 3.0 - half + 1.0);
    for v in inside {
        assert!(on_the_right(scene, v), "{what}: {v:?}");
    }
    let edge: Vec<_> = edges
        .iter()
        .filter(|v| v.on[0] == 0.0 && v.lift_mm == LAP_LIFT_MM)
        .collect();
    assert!(edge.len() > 10, "{what}");
    let e = lap_mm(mm);
    // The centre on the flat piece of the half below, through its first and last button.
    let uv = |at: &[u32], share: &[f32]| {
        let each = at.iter().zip(share);
        each.map(|(&v, &w)| Vec2::from(flat[v as usize].uv) * w)
            .sum::<Vec2>()
    };
    let piece = |v: u32| flat[v as usize].piece;
    for v in edge {
        assert!(!on_the_right(scene, v), "{what}: {v:?}");
        let own = own.buttons.iter().filter(|b| piece(b.at[2]) == v.piece);
        let own: Vec<_> = own
            .map(|b| uv(&b.at[2..], &b.share.map(|w| 2.0 * w)[2..]))
            .collect();
        let [first, last] = [own[0], own[own.len() - 1]];
        let along = (last - first).normalize();
        let off = f64::from(along.perp_dot(uv(&v.at, &v.share) - first).abs());
        assert!((off - e).abs() < 0.05, "{what}: {off} for {e}");
    }
}

/// Other buttons on a buttoned centre: the garment does not change, only how stiff it is there,
/// and it stays where it is. Taken off, all is as with the centre open. (An open centre is cut
/// along the body and a buttoned one straight, as on the fold: that is another garment.)
#[test]
fn other_buttons_do_not_move_the_garment() {
    for (json, curve) in [(ABITO, FRONT), (GUIDATA, FRONT), (GUIDATA, BACK)] {
        let mut engine = garment(json, 44);
        open(&mut engine, curve);
        let mut scene = worn(&engine);
        let bare = scene.garment().expect("ready").clone();
        let trim = scene.trim().to_vec();
        let none = WornButtons::default();
        assert_eq!((scene.button_revision(), scene.buttons()), (0, &none));

        buttons(&mut engine, curve, Some(12));
        assert!(engine.scene().pattern.laps().held().count() > 0);
        update(&mut scene, &engine);
        assert_eq!(scene.button_revision(), 1);
        // Its centre has no groove: the cloth above goes over it.
        for b in &scene.buttons().buttons {
            for v in b.at.map(|v| v as usize) {
                let [near, _] = scene.trim()[v];
                assert!(near[SEAM_A] < 63.9 && near[SEAM_B] < 63.9, "{near:?}");
            }
        }

        let before = scene.garment().expect("ready").clone();
        let (revision, stiff) = (scene.revision(), scene.stiff_revision());
        buttons(&mut engine, curve, Some(30));
        update(&mut scene, &engine);
        assert_eq!(scene.revision(), revision, "posed again");
        assert_eq!(scene.stiff_revision(), stiff + 1);
        assert_eq!(scene.button_revision(), 2);
        assert_eq!(scene.buttons().buttons[0].size_mm, 30.0);
        let after = scene.garment().expect("ready");
        assert_eq!(after.positions, before.positions);
        // A wider lap: never softer, and stiffer somewhere.
        let largest = |k: [f32; 4]| k.into_iter().fold(0.0_f32, |m, k| m.max(k.abs()));
        let grown = before.hinges.iter().zip(&after.hinges);
        let grown: Vec<_> = grown.map(|(a, b)| largest(b.k) / largest(a.k)).collect();
        assert!(grown.iter().all(|g| *g > 0.9999));
        assert!(grown.iter().any(|g| *g > 1.35));

        buttons(&mut engine, curve, None);
        open(&mut engine, curve);
        update(&mut scene, &engine);
        assert_eq!(*scene.buttons(), none);
        assert_eq!(scene.trim(), trim);
        assert_eq!(*scene.garment().expect("ready"), bare);
    }
}

/// At every size.
#[test]
fn a_buttoned_garment_is_posed_without_crossing_itself() {
    for (name, json) in [("abito", ABITO), ("gonna-guidata", GUIDATA)] {
        for size in [38, 40, 42, 44, 46, 48, 50, 52, 54] {
            let mut engine = garment(json, size);
            open(&mut engine, FRONT);
            let was = worn(&engine).pose_crosses();
            buttons(&mut engine, FRONT, Some(18));
            let scene = worn(&engine);
            assert!(!scene.buttons().buttons.is_empty(), "{name} {size}");
            assert!(!scene.pose_crosses(), "{name} {size}, open: {was}");
        }
    }
}
