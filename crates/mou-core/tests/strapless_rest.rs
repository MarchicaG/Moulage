//! Garments that hang from the bust, without straps: a bodice to the waist, a sheath to the hips
//! and below, a dress with a seam at the waist. How far their upper rim goes down at rest and after a
//! pull at the hem, with an ease of 0 to 20 mm, and the dress on one shoulder beside them.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss, clippy::float_cmp)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;
#[path = "common/rest_trial.rs"]
mod rest_trial;

use make_golden::{
    add_curve, add_piece, document_json, engine_at_golden_size, lines, on_middle_line, position,
};
use mou_core::scene::body::test_util::set_waist_girth;
use mou_core::{
    Command, CurveId, CurveKind, Edit, EditLabel, Engine, FabricPreset, FlattenIssueKind,
    GestureId, LandmarkKey, NodeId, RefLineKey,
};
use mou_sim::sew::LoopClass;
use rest_trial::{Trial, trial_with};

/// A seam whose sides differ by this much or more cannot be sewn, mm (as `golden.rs`).
const SEAM_TOL_MM: f64 = 1.0;
const ONE_SHOULDER: &str = include_str!("../../../tests/golden/abito-monospalla/project.json");

/// How far over the bust line the upper rim is, mm, and two high ones.
const RIM_MM: f32 = 25.0;
const HIGH_RIMS_MM: [f32; 2] = [45.0, 55.0];
/// How far under its lowest node a rim may run on the body, mm. Measured with the spline straight
/// out under the arm (`mou-geodesic`, `ASIDE_MM`): 10.3 at most.
const DIP_MM: f32 = 13.0;
/// How far under the underarm it is at the side and behind, at least, mm.
const UNDER_ARM_MM: f32 = 25.0;
/// The lines down: the centres, two princess lines and the side, degrees from the front.
const DOWN: [f32; 5] = [0.0, 32.0, 90.0, 145.0, 180.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// To the waist.
    Bodice,
    /// In one from the bust to the thigh.
    Sheath,
    /// The same with a seam at the waist.
    Dress,
}

/// Half a garment drawn on size 44 and cut twice, its rim `rim` mm over the bust line.
fn strapless(kind: Kind, rim: f32) -> String {
    let e = &mut engine_at_golden_size();
    let level = |e: &Engine, key| lines::line_height(e, key);
    let [bust, waist, hips] =
        [RefLineKey::Bust, RefLineKey::Waist, RefLineKey::Hips].map(|key| level(e, key));
    let mut heights = vec![bust + rim, bust, waist];
    if kind != Kind::Bodice {
        heights.extend([f32::midpoint(waist, hips), hips]);
    }
    // A node at every height of every line down; the princess line in front over the bust point.
    let nodes: Vec<Vec<NodeId>> = heights
        .iter()
        .map(|&y| {
            DOWN.map(|deg| {
                // Clear of the arm at the side and behind it.
                let under = e.scene().body.landmark(LandmarkKey::UnderarmL).y - UNDER_ARM_MM;
                let y = if deg < 90.0 { y } else { y.min(under) };
                let mut at = lines::torso_point(e, y, deg);
                if deg == 0.0 || deg == 180.0 {
                    at = on_middle_line(e, position(e, at));
                } else if deg < 90.0 && y == bust {
                    at = lines::landmark(e, LandmarkKey::BustApexL);
                }
                lines::add_node(e, at)
            })
            .to_vec()
        })
        .collect();
    let spline = CurveKind::Spline;
    add_curve(e, spline, nodes[0].clone());
    let hem = add_curve(e, spline, nodes[nodes.len() - 1].clone());
    if kind == Kind::Dress {
        add_curve(e, spline, nodes[2].clone());
    }
    // The mirror closes it at the centres.
    for k in 1..DOWN.len() - 1 {
        add_curve(e, spline, nodes.iter().map(|row| row[k]).collect());
    }
    let mut seeds = vec![f32::midpoint(bust, waist)];
    if kind == Kind::Dress {
        seeds.push(f32::midpoint(waist, hips));
    }
    for y in seeds {
        for (k, name) in ["Davanti", "Fianco davanti", "Fianco dietro", "Dietro"]
            .into_iter()
            .enumerate()
        {
            let at = lines::torso_point(e, y, f32::midpoint(DOWN[k], DOWN[k + 1]));
            add_piece(e, name, at);
        }
    }
    e.submit(Command::Edit {
        edit: Edit::SetSymmetry { on: true },
        gesture: None,
    });
    e.process();
    if kind != Kind::Bodice {
        let edit = Edit::SetCurveDrop {
            curve: hem,
            mm: 200.0,
        };
        make_golden::apply(e, edit, EditLabel::SetHemDrop);
    }
    assert_eq!(e.document().lines.curve_ids()[0], CurveId(0), "the rim");
    document_json(e.document())
}

/// The garments of the table, with their rim at `rim`.
fn garments(rim: f32) -> [(&'static str, String); 4] {
    [
        ("corpetto", strapless(Kind::Bodice, rim)),
        ("tubino", strapless(Kind::Sheath, rim)),
        ("bustier", strapless(Kind::Dress, rim)),
        ("monospalla", ONE_SHOULDER.to_owned()),
    ]
}

/// How far the rim goes, at the nine sizes in calico and at three in jersey. It asserts nothing.
/// `ONLY=tubino` for one garment, `RIM_MM=45` for another rim, `HELD_MM=2.5` for another girth
/// where the ease is held (with [`HOLD_BUST`](mou_core::scene::hang::HOLD_BUST) on).
#[test]
#[ignore = "a table, about ten minutes a garment"]
fn the_table_of_the_rim_at_the_bust() {
    let only = std::env::var("ONLY").ok();
    let held = std::env::var("HELD_MM")
        .ok()
        .map(|mm| mm.parse().expect("mm"));
    set_waist_girth(held);
    let rim = std::env::var("RIM_MM").map_or(RIM_MM, |mm| mm.parse().expect("mm"));
    for (name, json) in &garments(rim) {
        if only.as_deref().is_some_and(|only| only != *name) {
            continue;
        }
        let eases: &[f32] = match held {
            Some(_) => &[10.0, 20.0],
            None => &[0.0, 5.0, 10.0, 20.0],
        };
        for &ease in eases {
            for (fabric, step) in [(FabricPreset::Tela, 2), (FabricPreset::Jersey, 1)] {
                let sizes: Vec<u32> = match step {
                    2 => (38..=54).step_by(2).collect(),
                    _ => vec![38, 44, 54],
                };
                for size in sizes {
                    let what = format!("{name} {fabric:?}");
                    let edits = [Edit::SetFabric { fabric }];
                    let run = || trial_with(&what, json, Some(ease), size, &edits);
                    let row = format!(
                        "TABLE {name}-{fabric:?} ease {ease} girth {} size {size}",
                        held.unwrap_or(-1.0_f32)
                    );
                    match std::panic::catch_unwind(run) {
                        Ok(Some(t)) => println!(
                            "{row}: {:+.1} {:+.1} mm, tight {:.1}%, {:?}",
                            t.rims[0][0], t.rims[0][1], t.tight, t.failures
                        ),
                        Ok(None) => return,
                        Err(_) => println!("{row}: panicked"),
                    }
                }
            }
        }
    }
}

/// The garments of the table can be sewn: every piece flat, every seam closed, the rim one loop.
#[test]
fn the_garments_can_be_sewn() {
    for (name, json) in &garments(RIM_MM)[..3] {
        for (size, mm) in [(38, 0.0), (44, 10.0), (54, 10.0), (38, 20.0), (54, 20.0)] {
            let mut engine = Engine::new();
            engine.submit(Command::LoadDocument { json: json.clone() });
            engine.submit(Command::ApplySize {
                size,
                gesture: GestureId(1),
            });
            engine.submit(Command::Edit {
                edit: Edit::SetEase { mm },
                gesture: None,
            });
            engine.submit(Command::SetWorn { on: true });
            engine.settle();
            let view = engine.scene().pattern.view();
            let what = format!("{name} {size}, {mm} mm");
            assert_eq!(view.pieces.len(), engine.document().pieces.ids().len());
            for p in &view.pieces {
                assert!(p.outline.count > 3 && !p.stale, "{what}");
                // `Snug` is a note, not a warning.
                let fine = matches!(p.issue, None | Some(FlattenIssueKind::Snug));
                assert!(fine, "{what} {:?}: {:?}", p.id, p.issue);
            }
            assert!(!view.seams.is_empty(), "{what}");
            for seam in &view.seams {
                let [a, b] = seam.sewn_mm;
                assert!((a - b).abs() < SEAM_TOL_MM, "{what}: {seam:?}");
            }
            let loops = engine.scene().drape.loops();
            assert_eq!((loops.open_chains, loops.open_edges), (0, 0), "{what}");
            let high = loops.class.iter().filter(|c| **c == LoopClass::High);
            assert_eq!(high.count(), 1, "{what}: one rim it hangs from");
        }
    }
}

/// How far the rim of `json` goes at rest and after the pull, mm, and what is wrong; `None` without a
/// GPU.
fn rests(name: &str, json: &str, ease: f32, size: u32, fabric: FabricPreset) -> Option<Trial> {
    let edits = [Edit::SetFabric { fabric }];
    trial_with(
        &format!("{name} {fabric:?} ease {ease}"),
        json,
        Some(ease),
        size,
        &edits,
    )
}

/// The whole ease lengthens the rim too, and a rim longer than the body over the bust slides past it,
/// down to the hips: 62 to 371 mm at the nine sizes with 5 to 20 mm of ease. So it is held at the
/// bust (`scene::hang`, D193) and is nearly whole at the waist: the rim then moves by 2.6 mm at most.
#[test]
fn with_its_ease_it_holds() {
    let mut failures = Vec::new();
    for (name, json) in &garments(RIM_MM)[..3] {
        for (size, ease) in [(38, 10.0), (38, 20.0), (44, 10.0), (54, 10.0), (54, 20.0)] {
            let Some(t) = rests(name, json, ease, size, FabricPreset::Tela) else {
                return;
            };
            failures.extend(t.failures);
        }
        let Some(t) = rests(name, json, 10.0, 54, FabricPreset::Jersey) else {
            return;
        };
        failures.extend(t.failures);
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The body such a garment is cut on: snug at the bust, with its ease at the waist and the hips.
#[test]
fn the_ease_is_at_the_waist_and_the_hips() {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: strapless(Kind::Sheath, RIM_MM),
    });
    engine.submit(Command::Edit {
        edit: Edit::SetEase { mm: 10.0 },
        gesture: None,
    });
    engine.settle();
    let body = &engine.scene().body;
    // What the interface says of it.
    assert!(body.bust_held() && !body.waist_held());
    let [bust, waist, hips] = body.ease_gain_mm();
    assert!(
        bust.abs() < 1.0 && waist > 55.0 && hips > 55.0,
        "{bust} {waist} {hips}"
    );
}

/// Without ease it holds.
#[test]
fn without_ease_it_holds() {
    let mut failures = Vec::new();
    for size in [38, 44, 54] {
        let json = strapless(Kind::Bodice, RIM_MM);
        let Some(t) = rests("corpetto", &json, 0.0, size, FabricPreset::Tela) else {
            return;
        };
        failures.extend(t.failures);
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// A high rim holds too, at the largest sizes, with and without ease. It went down there by 28 to
/// 61 mm: under the arm its line dipped (see [`a_high_rim_is_level_under_the_arm`]), so the rim
/// was longer than the taut line round the body, and a rim with some 8 mm to spare slides (D191).
#[test]
fn a_high_rim_holds_at_the_largest_sizes() {
    let mut failures = Vec::new();
    for rim in HIGH_RIMS_MM {
        let json = strapless(Kind::Bodice, rim);
        for (size, ease) in [(50, 0.0), (52, 0.0), (52, 10.0), (54, 0.0), (54, 10.0)] {
            let name = format!("rim {rim}");
            let Some(t) = rests(&name, &json, ease, size, FabricPreset::Tela) else {
                return;
            };
            failures.extend(t.failures);
            let [rest, pulled] = t.rims[0];
            if rest.abs().max(pulled.abs()) > 3.0 {
                failures.push(format!(
                    "{name} {size} ease {ease}: {rest:+.1} {pulled:+.1} mm"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Between its nodes at the side and behind, all at one height, the line of the rim stays near
/// that height at every size. With the closest point alone it was 20 mm lower at 52 and 54 and 2
/// at 50.
#[test]
fn a_high_rim_is_level_under_the_arm() {
    let mut failures = Vec::new();
    for rim in [RIM_MM, 35.0, HIGH_RIMS_MM[0], HIGH_RIMS_MM[1]] {
        let json = strapless(Kind::Bodice, rim);
        for size in (38..=54).step_by(2) {
            let mut engine = Engine::new();
            engine.submit(Command::LoadDocument { json: json.clone() });
            engine.submit(Command::ApplySize {
                size,
                gesture: GestureId(1),
            });
            engine.settle();
            let (scene, drawn) = (engine.scene(), &engine.document().lines);
            let line = scene.curves.get(CurveId(0)).expect("the rim").polyline();
            let low = line.points.iter().map(|p| p.y).fold(f32::MAX, f32::min);
            let nodes = drawn.curve(CurveId(0)).expect("the rim").nodes;
            let node = nodes
                .iter()
                .map(|&id| {
                    let at = drawn.node_anchors()[drawn.node_index(id).expect("a node")];
                    position(&engine, at).y
                })
                .fold(f32::MAX, f32::min);
            println!(
                "rim {rim} size {size}: {:.1} mm under its nodes",
                node - low
            );
            if node - low > DIP_MM {
                failures.push(format!("rim {rim} size {size}: {:.1} mm", node - low));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The dress on one shoulder stays up as well. With the whole ease its rim went down by 14.3 to
/// 15.7 mm with the 5 mm of its file, over the 15 of D84, by 26 to 27 with 10 and 45 to 47 with
/// 20: the bare side of the rim was longer than the body and all of it sank round the strap. Held
/// at the bust (`scene::hang`) it goes down by about as much as without ease.
#[test]
fn the_dress_on_one_shoulder_stays_up() {
    let mut failures = Vec::new();
    for (size, ease) in [(38, 5.0), (44, 5.0), (44, 20.0), (54, 5.0)] {
        let Some(t) = rests("monospalla", ONE_SHOULDER, ease, size, FabricPreset::Tela) else {
            return;
        };
        failures.extend(t.failures);
        if t.rims[0].iter().any(|moved| moved.abs() > 7.0) {
            failures.push(format!("{size} ease {ease}: {:?} mm", t.rims[0]));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
