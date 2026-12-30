//! The border a waistband is sewn to holds its place (M8, D190): the garments with a waistband of
//! 40 mm in Tela, at rest after the fall and again after their hem is pulled up and let go. The
//! band is drawn straight up from that border, so where the border goes the band goes.
//!
//! The thresholds are those of D84, as `drape_golden.rs` reads them: the rim of the waist at most
//! the paper + 13 mm + 1%, its mean height within 15 mm of where it started. They are not moved to
//! make a case pass. And still by itself, with no two triangles across each other.
//!
//! The ease is what decides it, not the band, which the solver never sees: it lengthens the waist
//! too, 63 mm round for 10 mm, and a waist longer than the body slides down to where it fits. The
//! skirts have no ease in their files; the trousers have 10 mm and hold since the ease is held at the
//! waist (`scene::hang`, D191); without that they slid 50 to 67 mm.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[path = "common/rest_trial.rs"]
mod rest_trial;

use glam::Vec3A;
use mou_core::scene::body::test_util::set_waist_girth;
use mou_core::{Anchor, CurveId, Document, Edit, FabricPreset};
use mou_mesh::body::BodyAsset;
use mou_mesh::{Bvh, FaceId, SurfacePoint, VertexId};
use rest_trial::{Trial, trial_with};

const PANTALONI: &str = include_str!("../../../tests/golden/pantaloni/project.json");
const GUIDATA: &str = include_str!("../../../tests/golden/gonna-guidata/project.json");
const RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");

/// The most a piece may pull on paper, % (`docs/plans/M8-agio-vita.md`, T4): between the waist and
/// the hips the ease grows over 21 cm. At the nine sizes, with 10 and 20 mm, at most 10.0. Not
/// for no ease at all, where nothing is held: the trousers pull 12.8 at 44 and 15.0 at 54.
const TIGHT_PCT: f32 = 12.0;

/// At `size`, with the ease of the file, or with `ease` mm, and a waistband of 40 mm; `None`
/// without a GPU.
fn trial(name: &str, json: &str, ease: Option<f32>, size: u32) -> Option<Trial> {
    trial_in(name, json, ease, size, None)
}

/// The same in another fabric.
fn trial_in(
    name: &str,
    json: &str,
    ease: Option<f32>,
    size: u32,
    fabric: Option<FabricPreset>,
) -> Option<Trial> {
    let band = Edit::SetBand {
        curve: CurveId(0),
        mm: Some(40.0),
    };
    let fabric = fabric.map(|fabric| Edit::SetFabric { fabric });
    let edits: Vec<_> = fabric.into_iter().chain([band]).collect();
    trial_with(name, json, ease, size, &edits)
}

/// `json` with its waist, the first line, `mm` lower on the neutral body; what of the other lines
/// is left above it is taken off them.
fn lowered(json: &str, mm: f32) -> String {
    let mut doc: Document = serde_json::from_str(json).expect("a document");
    let bytes = mou_core::assets::base_body(doc.avatar.base).expect("built in");
    let asset = BodyAsset::decode(bytes).expect("valid");
    let (topo, pos) = (&asset.topology, &asset.neutral);
    let bvh = Bvh::build(topo, pos);
    let place = |at: Anchor| {
        let point = SurfacePoint::new(FaceId(at.face), [at.u, at.v]).expect("a point");
        point.position(topo, pos)
    };
    let waist = doc.lines.curve(CurveId(0)).expect("a waist").nodes.to_vec();
    let mut level = f32::MAX;
    for &id in &waist {
        let p = place(doc.lines.node(id).expect("a node"));
        let y = p.y - mm;
        level = level.min(y);
        let point = if p.x.abs() < 1e-3 {
            // On the middle line: the nearest vertex of it.
            let far = |v: &u32| {
                let q = pos[*v as usize];
                let side = (q.z > 40.0) == (p.z > 40.0);
                if q.x.abs() < 1e-3 && side {
                    (q.y - y).abs()
                } else {
                    f32::MAX
                }
            };
            let v = (0..topo.vertex_count()).min_by(|a, b| far(a).total_cmp(&far(b)));
            SurfacePoint::at_vertex(topo, VertexId(v.expect("a vertex")))
        } else {
            // Straight out from the axis of the trunk.
            let axis = Vec3A::new(0.0, y, 60.0);
            let out = Vec3A::new(p.x, y, p.z) - axis;
            let ray = mou_math::Ray::new(axis, out);
            let hit = bvh.raycast(topo, pos, &ray, f32::INFINITY);
            hit.expect("the skin").point
        };
        let [u, v] = point.uv;
        let at = Anchor {
            face: point.face.0,
            u,
            v,
        };
        doc.apply(&Edit::MoveNode { id, at }).expect("moved");
    }
    let lines: Vec<_> = doc
        .lines
        .curves()
        .map(|c| (c.id, c.nodes.to_vec()))
        .collect();
    for (id, mut nodes) in lines {
        let shared = nodes.iter().any(|n| waist.contains(n));
        if id == CurveId(0) || !shared {
            continue;
        }
        nodes.retain(|n| {
            waist.contains(n) || place(doc.lines.node(*n).expect("a node")).y < level - 15.0
        });
        doc.apply(&Edit::SetCurveNodes { id, nodes })
            .expect("fewer nodes");
    }
    serde_json::to_string(&doc).expect("json")
}

/// With the ease of the file, or with `ease` mm.
fn holds(name: &str, json: &str, ease: Option<f32>) {
    let mut failures = Vec::new();
    for size in [38, 44, 54] {
        let Some(trial) = trial(name, json, ease, size) else {
            return;
        };
        failures.extend(trial.failures);
        if ease != Some(0.0) && trial.tight > TIGHT_PCT {
            failures.push(format!("{name} {size}: pulls {:.1}%", trial.tight));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// A slippery fabric and a stiff one hold as calico does (D191).
#[test]
fn the_waist_of_trousers_holds_in_silk_and_in_denim() {
    let mut failures = Vec::new();
    for fabric in [FabricPreset::Seta, FabricPreset::Jeans] {
        for size in [38, 44, 54] {
            let name = format!("pantaloni {fabric:?}");
            let Some(trial) = trial_in(&name, PANTALONI, None, size, Some(fabric)) else {
                return;
            };
            failures.extend(trial.failures);
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The table `WAIST_EASE_GIRTH_MM` is chosen from (`docs/plans/M8-agio-vita.md`, T1): the ease
/// held at the waist to a girth of 0 to 20 mm, at the nine sizes. It asserts nothing.
#[test]
#[ignore = "a table, about half an hour"]
fn the_table_of_the_hold_at_the_waist() {
    for (name, json) in [("pantaloni", PANTALONI), ("gonna-guidata", GUIDATA)] {
        for ease in [10.0, 20.0] {
            for girth in [
                0.0, 2.5, 5.0, 6.0, 7.0, 7.5, 8.0, 8.5, 9.0, 10.0, 15.0, 20.0,
            ] {
                set_waist_girth(Some(girth));
                for size in (38..=54).step_by(2) {
                    // A case that never comes to rest is a line of the table too.
                    let run = || trial(name, json, Some(ease), size);
                    let t = match std::panic::catch_unwind(run) {
                        Ok(Some(t)) => t,
                        Ok(None) => return,
                        Err(_) => {
                            println!(
                                "TABLE {name} ease {ease} girth {girth} size {size}: panicked"
                            );
                            continue;
                        }
                    };
                    println!(
                        "TABLE {name} ease {ease} girth {girth} size {size}: {:+.1} {:+.1} mm, \
                         tight {:.1}%, {:?}",
                        t.rims[0][0], t.rims[0][1], t.tight, t.failures
                    );
                }
            }
        }
    }
    set_waist_girth(None);
}

#[test]
fn the_waist_of_trousers_holds() {
    holds("pantaloni", PANTALONI, None);
}

/// The most ease there is, and the straight skirt.
#[test]
fn the_waist_holds_at_any_ease() {
    holds("pantaloni, 20 mm", PANTALONI, Some(20.0));
    for ease in [10.0, 20.0] {
        holds("gonna-guidata", GUIDATA, Some(ease));
    }
}

/// A garment that starts under the waist of the body is held where it starts (D191).
#[test]
fn a_low_waist_holds() {
    for mm in [30.0, 90.0] {
        for (name, json) in [("pantaloni", PANTALONI), ("gonna-guidata", GUIDATA)] {
            let what = format!("{name} {mm} mm lower");
            holds(&what, &lowered(json, mm), Some(10.0));
        }
    }
}

#[test]
fn the_waist_of_trousers_without_ease_holds() {
    holds("pantaloni, no ease", PANTALONI, Some(0.0));
}

#[test]
fn the_waist_of_a_straight_skirt_holds() {
    holds("gonna-guidata", GUIDATA, None);
}

#[test]
fn the_waist_of_a_wheel_skirt_holds() {
    holds("gonna-ruota", RUOTA, None);
}
