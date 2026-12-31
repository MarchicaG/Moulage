//! `scene/zip_drag` and `scene/band_drag` (M8-T19, budget 1 ms, 0.1 measured): one step
//! of the slider of the zip and one of the height of the waistband, on the trousers of the menu
//! Esempi at size 44 with the table open, from the edit to the table settled: the closures
//! (`mou_core::scene::closures`), the bands (`mou_core::scene::bands`), the cutting lines, the
//! notches, the verdict and the layout. With no zip and no band neither costs anything.
//!
//! `scene/facings_abito` (M8, budget 0.3 ms): the facings of the neckline and of the armholes of
//! `tests/golden/abito` at size 44 made again, from the edit of a width to the table settled.
//!
//! `scene/pockets` (M8, `docs/plans/M8-tasche.md` T3, budget 0.2 ms): the pocket in the side of
//! the same dress found again, on both sides, its bags cut, from the edit of its opening to the
//! table settled.
//!
//! `scene/laps_abito` (M8, `docs/plans/M8-bottoni.md` T3, budget 0.3 ms): the buttoned front of the
//! same dress, bodice and skirt, made again with its facings, from the edit of the margin of the
//! neckline to the table settled.
//!
//! `scene/collars_camicetta` (M10, `docs/plans/M10-colletto.md` T4, budget 0.3 ms): the shirt collar of
//! `tests/golden/camicetta` found and cut again, with the front it closes, from the same edit.
//!
//! `scene/cuff_drag` (M10, "Polsino", budget 1 ms): one step of the slider of the cuff of
//! `tests/golden/corpetto-manica-lunga`. `scene/cuff_put` (budget 16 ms, a frame) is the same step with
//! the end of the gesture, when the end of the sleeve goes along the arm and the sleeve is cut and
//! flattened again, as when a node is dragged.
//!
//! `scene/elastic_put` (M11, budget 1 ms, 0.2 measured): the elastic at the waist of
//! `tests/golden/gonna-guidata` put and taken off in turn: the pieces opened or closed, their seams, the
//! casing and the verdict.

use criterion::{Criterion, criterion_group, criterion_main};
use mou_core::{
    Closure, ClosureFrom, ClosureKind, Command, CurveId, EdgeKey, Edit, Engine, GestureId, Mode,
    Pocket,
};

const SIZE: u32 = 44;
const WAIST: CurveId = CurveId(0);
const SIDE: CurveId = CurveId(2);

fn garment(file: &str) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/golden")
        .join(file);
    let json = std::fs::read_to_string(&path).expect("the example");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::ApplySize {
        size: SIZE,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine.write_update_json();
}

fn zip(mm: f64) -> Edit {
    Edit::SetClosure {
        curve: SIDE,
        closure: Some(Closure {
            from: ClosureFrom::Start,
            mm: Some(mm),
            kind: ClosureKind::Zip,
        }),
    }
}

fn band(mm: f64) -> Edit {
    Edit::SetBand {
        curve: WAIST,
        mm: Some(mm),
    }
}

fn closing(c: &mut Criterion) {
    let mut group = c.benchmark_group("scene");
    for (name, steps) in [
        ("zip_drag", [zip(150.0), zip(180.0)]),
        ("band_drag", [band(40.0), band(60.0)]),
    ] {
        let mut engine = garment("pantaloni/esempio.json");
        let mut n = 0;
        group.bench_function(name, |b| {
            b.iter(|| {
                n += 1;
                engine.submit(Command::Edit {
                    edit: steps[n % 2].clone(),
                    gesture: Some(GestureId(7)),
                });
                settle(&mut engine);
            });
        });
        // The table is that of the last step, and nothing was refused.
        let view = engine.scene().pattern.view();
        let (closure, band) = (view.closures[0], view.bands[0]);
        assert_eq!((closure.problem, band.problem), (None, None));
        match steps[n % 2] {
            Edit::SetBand { mm, .. } => assert_eq!(Some(band.height_mm), mm),
            _ => assert_eq!(view.closures[0].asked_mm, [Some(150.0), Some(180.0)][n % 2]),
        }
    }
    group.finish();
}

fn facings(c: &mut Criterion) {
    let mut engine = garment("abito/project.json");
    let lines = engine.scene().pattern.view().faceable.clone();
    let face = |curve, mm| Edit::SetFacing {
        curve,
        mm: Some(mm),
    };
    for &curve in &lines {
        engine.submit(Command::Edit {
            edit: face(curve, 60.0),
            gesture: None,
        });
    }
    settle(&mut engine);
    let mut n = 0;
    c.benchmark_group("scene")
        .bench_function("facings_abito", |b| {
            b.iter(|| {
                n += 1;
                engine.submit(Command::Edit {
                    edit: face(lines[0], [50.0, 45.0][n % 2]),
                    gesture: Some(GestureId(7)),
                });
                settle(&mut engine);
            });
        });
    let facings = &engine.scene().pattern.view().facings;
    assert_eq!(facings.len(), 2);
    assert!(facings.iter().all(|f| f.problem.is_none()));
    assert_eq!(facings[0].width_mm, [50.0, 45.0][n % 2]);
}

fn pockets(c: &mut Criterion) {
    let mut engine = garment("abito/project.json");
    let curve = CurveId(14);
    let mut n = 0;
    c.benchmark_group("scene").bench_function("pockets", |b| {
        b.iter(|| {
            n += 1;
            let mm = [150.0, 160.0][n % 2];
            let from = ClosureFrom::Start;
            engine.submit(Command::Edit {
                edit: Edit::SetPocket {
                    curve,
                    pocket: Some(Pocket { from, mm }),
                },
                gesture: Some(GestureId(7)),
            });
            settle(&mut engine);
        });
    });
    let (set, cuts) = engine.scene().pattern.pockets();
    assert_eq!(set.pockets.len(), 1);
    assert_eq!(set.pockets[0].problem, None);
    assert_eq!(cuts.parts().len(), 2);
}

fn laps(c: &mut Criterion) {
    let mut engine = garment("abito/project.json");
    engine.submit(Command::SetButtons {
        curve: CurveId::CENTRE_FRONT,
        mm: Some(15),
        gesture: GestureId(6),
    });
    settle(&mut engine);
    // The neckline: the free edge next to the upper end of the centre.
    let pattern = &engine.scene().pattern;
    let set = pattern.laps();
    let top = set.laps().iter().find(|l| {
        let first = l.buttons_mm.first();
        first.is_some_and(|mm| (mm - 17.5).abs() < 1e-6)
    });
    let top = top.expect("the bodice");
    let piece = pattern.seam_pieces().nth(top.piece as usize);
    let piece = piece.expect("a piece");
    let edges = &pattern.opened(piece).expect("flattened").edges;
    let count = edges.len();
    let beside = if top.downward { count - 1 } else { 1 };
    let curve = CurveId(edges[(top.edge as usize + beside) % count].curve);
    let mut n = 0;
    c.benchmark_group("scene")
        .bench_function("laps_abito", |b| {
            b.iter(|| {
                n += 1;
                engine.submit(Command::Edit {
                    edit: Edit::SetEdgeAllowance {
                        edge: EdgeKey { piece, curve },
                        mm: Some([9.0, 10.0][n % 2]),
                    },
                    gesture: Some(GestureId(7)),
                });
                settle(&mut engine);
            });
        });
    let laps = engine.scene().pattern.laps();
    assert_eq!((laps.held().count(), laps.parts().len()), (2, 2));
}

fn collars(c: &mut Criterion) {
    let mut engine = garment("camicetta/project.json");
    let (on, gesture) = (true, GestureId(6));
    let curve = engine.scene().pattern.view().collarable[0];
    engine.submit(Command::SetCollar { curve, on, gesture });
    engine.submit(Command::EndGesture { gesture });
    settle(&mut engine);
    let pieces = engine.scene().pattern.view().pieces.iter();
    let mut at_neck = pieces.filter(|p| p.edges.iter().any(|e| e.curve == curve));
    let piece = at_neck.next().expect("the front").id;
    let mut n = 0;
    c.benchmark_group("scene")
        .bench_function("collars_camicetta", |b| {
            b.iter(|| {
                n += 1;
                engine.submit(Command::Edit {
                    edit: Edit::SetEdgeAllowance {
                        edge: EdgeKey { piece, curve },
                        // More than the back, so that the stand has it too.
                        mm: Some([11.0, 12.0][n % 2]),
                    },
                    gesture: Some(GestureId(7)),
                });
                settle(&mut engine);
            });
        });
    let collars = engine.scene().pattern.collars();
    assert_eq!((collars.held().count(), collars.parts().len()), (1, 2));
    assert_eq!(collars.collars()[0].margin_mm, [11.0, 12.0][n % 2]);
}

fn cuffs(c: &mut Criterion) {
    let (curve, gesture) = (CurveId(11), GestureId(7));
    let mut group = c.benchmark_group("scene");
    for ends in [false, true] {
        let mut engine = garment("corpetto-manica-lunga/project.json");
        let mut n = 0;
        group.bench_function(if ends { "cuff_put" } else { "cuff_drag" }, |b| {
            b.iter(|| {
                n += 1;
                let mm = Some([60.0, 65.0][n % 2]);
                engine.submit(Command::SetCuff { curve, mm, gesture });
                if ends {
                    engine.submit(Command::EndGesture { gesture });
                }
                settle(&mut engine);
            });
        });
        let cuff = engine.scene().pattern.view().cuffs[0];
        assert_eq!(cuff.problem, None);
        assert_eq!(cuff.height_mm, [60.0, 65.0][n % 2]);
    }
}

fn elastic(c: &mut Criterion) {
    let gesture = GestureId(7);
    let mut engine = garment("gonna-guidata/project.json");
    let mut n = 0;
    c.benchmark_group("scene")
        .bench_function("elastic_put", |b| {
            b.iter(|| {
                n += 1;
                let (curve, mm) = (WAIST, (n % 2 == 1).then_some(25.0));
                engine.submit(Command::SetElastic { curve, mm, gesture });
                engine.submit(Command::EndGesture { gesture });
                settle(&mut engine);
            });
        });
    // The one of the last iteration, or one more: it is really there, and holds.
    let (curve, mm) = (WAIST, Some(25.0));
    engine.submit(Command::SetElastic { curve, mm, gesture });
    engine.submit(Command::EndGesture { gesture });
    settle(&mut engine);
    let elastic = &engine.scene().pattern.view().elastics[0];
    assert_eq!(elastic.problem, None);
    assert!(elastic.ratio > 1.3, "{}", elastic.ratio);
}

criterion_group!(
    benches, closing, facings, pockets, laps, collars, cuffs, elastic
);
criterion_main!(benches);
