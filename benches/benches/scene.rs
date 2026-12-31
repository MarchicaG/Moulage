//! Scene benchmarks: the derived data the engine recomputes when the document changes (D27).
//!
//! `scene/body_update`: the whole body chain of a measurement change (fit, morph, normals,
//! BVH refit, tailoring form with its normals and BVH refit, reference polylines, measured
//! values), with the form of a new document, rotating over the nine sizes of the
//! table so that every iteration is a new body.
//!
//! `scene/body_update_ease`: the frame of `body_update` with an ease of 10 mm, as in a drag of
//! the sizes of a garment with ease (M3-T31, budget 2 ms as `body_update`): the ease node too
//! (the ease of the form, its normals and BVH, the gains), with the ease field of the shape
//! before the drag (M3-d R2: rebuilt after the gesture, `body/ease_field`).
//!
//! `scene/body_update_apart`: the frame of `body_update_ease` with two garments apart, a skirt
//! held at the waist under a top (M8, via B of `docs/plans/M8-agio-vita.md`): one more ease,
//! its normals and its refitted tree, and the working surface over from one to the other
//! (budget 2 ms as `body_update`).
//!
//! `scene/curve_drag`: one frame of a node dragged in the lines mode, with ten curves on the
//! body: the move, the princess line through the node evaluated again (a soft curve of three
//! nodes), the lengths for the UI, the draw list (references, curves, nodes) and the update.
//! The node goes back and forth across the bust, so every iteration is a new curve.
//!
//! `scene/cut_update`: one frame of a line dragged in the lines mode with two pieces on the
//! body: the reference bodice of `tests/golden/` at size 44, a node of the waist on the front
//! moved up and down by a few millimetres. Each frame evaluates the waist again, overlays every
//! curve, cuts the body, resolves the two pieces and rebuilds their triangles (D31, D39;
//! budget 16 ms, target 6 ms).
//!
//! `scene/cut_update_mirror`: the frame of `cut_update` with the mirror on (M3-T15): the
//! middle line of the body cuts with the curves, as the centre front and the centre back
//! (budget 16 ms, as `cut_update`).
//!
//! `scene/pattern_update`: the frame of `cut_update` beside the table (M2-T18, budget 16 ms):
//! the same node dragged in the pattern mode, with the clock of the frame loop capping the
//! flattening at `PATTERN_BUDGET_MS`. Each frame also extracts the two pieces from the new cut,
//! finds the back unchanged, flattens the front again from the conformal map, outlines it and
//! lays out the table and the `pattern` section with its geometry.
//!
//! `scene/margin_drag`: one frame of a margin dragged on the table (M2-T25, budget 4 ms): the
//! reference bodice of `tests/golden/` at size 44 in the pattern mode, the margin of the
//! first seam of the front pulled out and in by a millimetre at every frame. Each frame
//! merges the edit into the gesture, draws again the cut line of the front (the union of
//! `i_overlay`) and its notches, rebuilds the `pattern` section and its geometry, and writes
//! the update. Nothing is flattened, no seam is found again.
//!
//! `scene/spread_drag`: one frame of the fan of a hem dragged on the table (M3-T24, D59, budget
//! 4 ms): the skirt in four gores of the tests (`tests/common/garments.rs`) at size 44 in the
//! pattern mode, four pieces along its hem, the hem lengthened to 500 mm (as the circle skirt
//! of the plan M3, 2.4) and opened to a fan of 60° (the opened outline has some 3 points more
//! per slit, a slit every 5 mm of hem), the handle at the end of the hem of the first gore
//! pulled out and in by 2.5 mm at every frame, between 10 and 110 mm from the `down`. Each
//! frame merges the one edit of the fan into the gesture, derives the ratio of each of the
//! four pieces for the new fan and opens it again from its lengthened outline, finds the
//! seams, draws again the four cut lines and their notches, rebuilds the `pattern` section
//! and its geometry, and writes the update (a frame where the fan is caught by a multiple of
//! 45° writes nothing). Nothing is flattened. Before the measure it prints what a margin
//! dragged costs on the skirt opened and closed: the share of the cut line of the longer
//! outline.
//!
//! `scene/ease_drag`: one frame of the ease slider dragged beside the table (M3-T31, budget
//! 16 ms): the reference bodice of `tests/golden/` at size 44 in the pattern mode, its ease
//! moved between 5 and 15 mm by a tenth of a millimetre at every frame, with the clock of the
//! frame loop. Each frame redoes the ease node (the ease of the form with the field of the
//! form, which the drag never rebuilds, its normals and BVH, the references, the gains), every
//! curve, the cut, the two pieces and their flattening up to the preview, the table, and the
//! update.
//!
//! `scene/ease_drag_held` (M8, D191, same budget): the same on the trousers of `tests/golden/`,
//! which hang from the waist, where the ease is held: the garment is read again at every edit, and
//! kept as it was through the gesture.
//!
//! `scene/regen_20`: twenty pieces regenerated at once (M2-T18, budget 150 ms on one thread,
//! D39): the grid of `lines::torso_grid` (four girths, eight verticals) with a piece in twenty
//! of its regions, in the pattern mode, and a new height at every iteration without a clock:
//! the body, the curves, the cut, then the twenty pieces extracted, flattened from scratch and
//! outlined, and the table.
//!
//! `scene/export_pdf`: the frame of an `exportPdf` (M2-T30, provisional budget 5 ms): the
//! reference bodice of `tests/golden/` at size 44 in the pattern mode, the chain already
//! settled, "A4 da unire" pressed: the frame finds nothing pending, lays the pieces out on
//! the sheets, writes the PDF into the buffer of the engine and the update with its event;
//! then the buffer is taken, as `takeExport()` does.
//!
//! `scene/pointer_hover`: one frame of a mouse hovering in the lines mode over twenty
//! curves (the ten of `curve_drag`, twice), front view, the mirror on as in a new project
//! (M3-T15: over the middle line and off the body the pointer looks at both halves): the hit test (nodes, curves, body), the snap (landmarks, reference
//! lines, surface), the draw list with the hover and snap highlights, and the update. The
//! pointer zigzags across the torso, so most frames hit or snap to something new.
//!
//! `scene/guide_update`: the facts of the guide (M5-T01, budget 0.2 ms) as in a frame where a
//! line moved: the reference bodice of `tests/golden/` at size 44 in the pattern mode, the
//! mirror off and then on (half the iterations each), every reference tested again along
//! every line, and the zones, the pieces, the hems, the centres and "printable" counted. An
//! update where nothing moved tests nothing (`tests/guide_view.rs`).
//!
//! `scene/sizes_check`: the check of the nine sizes of `tests/golden/abito` (M5-T08, budget
//! 3 s), with the clock of the frame loop, from the update after a change of the ease (which
//! empties it and starts it again) to the update that brings the ninth size: every slice, the
//! service engine already made (it is made once per session). The engine of the UI is in the
//! body mode, so that its own table does not run. `scene/sizes_check_slice`: the longest
//! update of that check (budget 6 ms): what a frame pays for it at worst.
//! `scene/sizes_check_first`: the longest update of the first check of a session (budget
//! 6 ms, M5-1 m8): from the update that asks it, the service engine not made yet (its tree,
//! its body scene, the engine, the first ease field), to the one that brings the ninth size;
//! or, if longer, of a check with ease after one without (the service engine made, its body
//! without a field: the tree of the first field in a slice of its own, D148). A new engine of
//! the UI per iteration, made outside the measure.
//!
//! `scene/export_pdf_sizes3`: the frame of an `exportPdf` of the abito at 42, 44 and 46
//! nested on "A4 da unire" (M5-T09, budget 5 ms), the check of the sizes done: the frame
//! finds the three prints the check kept, aligns them on the seeds, lays the union out on the
//! sheets, writes the PDF and the update with its event; then the buffer is taken.
//!
//! `scene/sketch_plan`: the plan of the edits of a sketch (M6-T04, budget 20 ms): the
//! one-shoulder dress of `tests/sketches/abito-monospalla.json`, 40 points, ten lines, six
//! darts, four pieces and a wheel, planned on a new engine at size 44 (`Engine::plan_sketch`):
//! every point placed, every line traced or evaluated, the checks of the lines and pieces, and
//! the edits. Nothing is applied.
//!
//! `scene/sketch_check`: the verification of a sketch (M6-T05, budget 1.5 s, `docs/plans/M6.md`
//! §6): the one-shoulder dress of `tests/sketches/abito-monospalla.json` sent with
//! `drawSketch` to a new engine at size 44 with nothing drawn, the first of a session (its
//! service engine made by it), with the clock of the frame loop: the sum of the updates from
//! the one that takes the command to the one that accepts it. `scene/sketch_check_slice`: the
//! longest of those updates (budget 6 ms): what a frame pays for it at worst. The engine of
//! the UI has no ease, the sketch has: the first ease field of the service body is the cold
//! one, its tree built in a slice of its own (D148). A new engine of
//! the UI per iteration, made outside the measure.
//!
//! `scene/sketch_apply`: the garment of an accepted sketch put on the scene (M6-T06, budget
//! 16 ms, `docs/plans/M6.md` §15): the one-shoulder dress checked on a new engine at size 44
//! in the table, with the clock of the frame loop; the longest update from the one that
//! accepts the sketch and puts its garment (the document replaced in the gesture of the
//! sketch) to the one after which the scene has caught up with it
//! (`Engine::garment_arriving`): the body with the first ease field of the sketch, the
//! curves, the cut and the flattening of the four pieces, in slices of 8 ms.
//!
//! `scene/sketch_plan_worst`: the longest slice of the plan of the sketches with the most
//! work for one (review M6-a-1 M5, M6-a-2 m13, budget 6 ms as a slice of the check), planned
//! on an engine at size 44 slice by slice (`Engine::plan_sketch_start`, then
//! `Engine::plan_sketch_step` until the end): the band of `make_sketches::banded_skirt`, 40
//! points, 18 lines (16 columns), 7 pieces and a full wheel on the waist and the ring (the
//! slices of the hems); the same band with 24 soft lines of 16 and 24 points on 38 points,
//! refused once every line is drawn (the slices of the lines and the overlaps).

#[path = "../../crates/mou-core/tests/common/lines.rs"]
mod lines;

// The control images of the recipes need the `gpu` feature of `mou-core`, not declared here;
// `lines` is a module of the recipes too.
#[allow(dead_code, unexpected_cfgs, clippy::duplicate_mod)]
#[path = "../../crates/mou-core/examples/make_golden.rs"]
mod make_golden;

// The bands of `scene/sketch_plan_worst` (its own copy of the recipes).
#[allow(dead_code, unexpected_cfgs, clippy::duplicate_mod)]
#[path = "../../crates/mou-core/examples/make_sketches.rs"]
mod make_sketches;

// The skirt in four gores of `scene/spread_drag`.
#[allow(dead_code)]
#[path = "../../crates/mou-core/tests/common/garments.rs"]
mod garments;

use std::hint::black_box;

use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, Criterion, criterion_group, criterion_main};
use glam::Vec3A;
use mou_core::scene::hang::Under;
use mou_core::{
    BodyScene, Command, CurveId, Document, EdgeEnd, EdgeKey, Edit, EditLabel, Engine, GestureId,
    GuideInput, GuideScene, LandmarkKey, Measurement, Measurements, Mode, Paper, Paths,
    PatternEdgeKind, PatternTarget, PieceStatus, PointerDevice, PointerPhase,
};
use mou_math::Ray;
use mou_mesh::body::{BODY_FEMALE_V1, BodyAsset, HoldAt, SIZES_IT, waist_and_hips};

/// `scene/body_update_apart` (module docs).
fn body_update_apart(group: &mut BenchmarkGroup<'_, WallTime>) {
    group.bench_function("body_update_apart", |b| {
        let bytes = mou_core::assets::base_body(BODY_FEMALE_V1).expect("built in");
        let asset = BodyAsset::decode(bytes).expect("valid asset");
        // A skirt held at the waist under a top with its whole ease, 25 mm over it.
        let (waist, _) = waist_and_hips(&asset, &asset.neutral).expect("a waist");
        let under = [Under {
            hold: Some(HoldAt::Waist(0.0)),
            top: waist,
            above: waist + 25.0,
        }];
        let mut body = BodyScene::new(asset);
        let sizes: Vec<Measurements> = SIZES_IT
            .iter()
            .map(|row| Measurements::from_array(row.measurements()).expect("in range"))
            .collect();
        // The first ease builds the field and the surface of the second garment.
        let form = mou_core::DEFAULT_FORM;
        assert!(body.update_apart(&sizes[0], form, 10.0, None, &under, false));
        assert_eq!(body.garments(), 2);
        let mut i = 0;
        b.iter(|| {
            i = (i + 1) % sizes.len();
            // Guard: every iteration is a new body, its ease field held (M3-d R2).
            assert!(body.update_apart(black_box(&sizes[i]), form, 10.0, None, &under, true));
            black_box(body.revision());
        });
        assert!(body.ease_field_behind());
    });
}

fn scene(c: &mut Criterion) {
    let mut group = c.benchmark_group("scene");

    group.bench_function("body_update", |b| {
        let bytes = mou_core::assets::base_body(BODY_FEMALE_V1).expect("built in");
        let asset = BodyAsset::decode(bytes).expect("valid asset");
        let mut body = BodyScene::new(asset);
        let sizes: Vec<Measurements> = SIZES_IT
            .iter()
            .map(|row| Measurements::from_array(row.measurements()).expect("in range"))
            .collect();
        let mut i = 0;
        b.iter(|| {
            i = (i + 1) % sizes.len();
            // Guard: every iteration is a new body, not a cached one.
            assert!(body.update(black_box(&sizes[i]), mou_core::DEFAULT_FORM, 0.0, None));
            black_box(body.revision());
        });
    });

    group.bench_function("body_update_ease", |b| {
        let bytes = mou_core::assets::base_body(BODY_FEMALE_V1).expect("built in");
        let asset = BodyAsset::decode(bytes).expect("valid asset");
        let mut body = BodyScene::new(asset);
        let sizes: Vec<Measurements> = SIZES_IT
            .iter()
            .map(|row| Measurements::from_array(row.measurements()).expect("in range"))
            .collect();
        // The first ease builds the field and the tree of its workspace, before the drag.
        assert!(body.update(&sizes[0], mou_core::DEFAULT_FORM, 10.0, None));
        let mut i = 0;
        b.iter(|| {
            i = (i + 1) % sizes.len();
            // Guard: every iteration is a new body, its ease field held (M3-d R2).
            assert!(body.update_in_gesture(
                black_box(&sizes[i]),
                mou_core::DEFAULT_FORM,
                10.0,
                None
            ));
            black_box(body.revision());
        });
        assert!(body.ease_field_behind());
    });

    body_update_apart(&mut group);

    group.bench_function("curve_drag", |b| {
        let mut engine = Engine::new();
        engine.submit(Command::SetMode { mode: Mode::Lines });
        let curves = lines::ten_curves(&mut engine);
        engine.process();
        let node = curves[0].1[1];
        let across = lines::across_bust(&engine, true, 40);
        let span = 2 * across.len() - 2;
        let mut i = 0;
        b.iter(|| {
            i = (i + 1) % span;
            let k = if i < across.len() { i } else { span - i };
            lines::move_node(&mut engine, node, across[k], 1);
            engine.process();
            black_box(engine.write_update_json());
        });
        assert_eq!(engine.curves_pending(), 0);
    });

    cut_update(&mut group, "cut_update", false);
    cut_update(&mut group, "cut_update_mirror", true);

    group.bench_function("pointer_hover", |b| {
        let mut engine = Engine::new();
        engine.submit(Command::SetMode { mode: Mode::Lines });
        // Twenty curves: the ten of the scenario, twice.
        lines::ten_curves(&mut engine);
        lines::ten_curves(&mut engine);
        engine.process();
        engine.write_update_json();
        let path = hover_path(&engine, 200);
        let mut i = 0;
        b.iter(|| {
            i = (i + 1) % path.len();
            let (x_px, y_px) = path[i];
            engine.submit(Command::Hover {
                x_px,
                y_px,
                device: PointerDevice::Mouse,
            });
            engine.process();
            black_box(engine.write_update_json());
        });
    });

    group.finish();
}

/// The frame of a cut on the golden bodice; with `mirror` on (M3-T15) the middle line cuts with
/// the curves, as the two centres.
fn cut_update(group: &mut BenchmarkGroup<'_, WallTime>, name: &str, mirror: bool) {
    group.bench_function(name, |b| {
        // `make_golden::golden_dir` is relative to the manifest of `mou-core`.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/golden")
            .join(make_golden::Garment::Bodice.dir())
            .join("project.json");
        let text = std::fs::read_to_string(&path).expect("the golden bodice");
        let mut doc: Document = serde_json::from_str(&text).expect("a document");
        doc.symmetry = mirror;
        let mut engine = Engine::new();
        make_golden::replay(&mut engine, &doc);
        engine.submit(Command::SetMode { mode: Mode::Lines });
        engine.process();
        assert_eq!(engine.mirror_on(), mirror);
        let (node, steps) = waist_node_steps(&engine, 12);
        let span = 2 * steps.len() - 2;
        let mut i = 0;
        b.iter(|| {
            i = (i + 1) % span;
            let k = if i < steps.len() { i } else { span - i };
            lines::move_node(&mut engine, node, steps[k], 1);
            engine.process();
            black_box(engine.write_update_json());
        });
        assert_eq!(engine.curves_pending(), 0);
        for &id in engine.document().pieces.ids() {
            assert_eq!(engine.scene().pieces.status(id).0, PieceStatus::Ok);
        }
    });
}

/// A node of the waist on the front, between the centre and the front dart, and `count`
/// places for it on the body, 1 mm apart, going down from where it is.
fn waist_node_steps(engine: &Engine, count: u16) -> (mou_core::NodeId, Vec<mou_core::Anchor>) {
    let lines = &engine.document().lines;
    // The waist is the fifth curve of the bodice; the darts the last two.
    let waist = lines.curve_at(4);
    let darts: Vec<_> = [7, 8]
        .iter()
        .flat_map(|&k| lines.curve_at(k).nodes.to_vec())
        .collect();
    let body = &engine.scene().body;
    let surface = body.surface();
    let (node, start) = waist
        .nodes
        .iter()
        .filter(|n| !darts.contains(n))
        .map(|&n| {
            let at = lines.node(n).expect("a node");
            let p = body
                .surface_point(at)
                .expect("on the body")
                .position(surface.topo, surface.pos);
            (n, p)
        })
        .find(|(_, p)| p.z > 0.0 && (30.0..60.0).contains(&p.x))
        .expect("a node of the waist on the front");
    let steps = (0..count)
        .map(|k| {
            let ray = Ray::new(
                Vec3A::new(start.x, start.y - f32::from(k), 1000.0),
                Vec3A::new(0.0, 0.0, -1.0),
            );
            let hit = body.raycast(&ray, f32::INFINITY).expect("on the body");
            mou_core::scene::anchor(hit.point)
        })
        .collect();
    (node, steps)
}

/// The reference bodice of `tests/golden/` at size 44, every curve exact.
fn golden_bodice() -> Engine {
    golden_garment(make_golden::Garment::Bodice.dir())
}

/// The garment `dir` of `tests/golden/`, with its own ease and measurements.
fn golden_garment(dir: &str) -> Engine {
    // `make_golden::golden_dir` is relative to the manifest of `mou-core`.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/golden")
        .join(dir)
        .join("project.json");
    let text = std::fs::read_to_string(&path).expect("a golden garment");
    let doc: Document = serde_json::from_str(&text).expect("a document");
    let mut engine = Engine::new();
    make_golden::replay(&mut engine, &doc);
    engine
}

/// Frames until no curve is stale and no piece waits for its flattening, then one more.
fn settle(engine: &mut Engine) {
    engine.settle();
    engine.write_update_json();
}

/// The clock of the frame loop: milliseconds since the first reading.
fn now_ms() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
        * 1000.0
}

/// `count` pointer positions zigzagging across the torso, from the neck to the crotch, CSS px.
fn hover_path(engine: &Engine, count: u16) -> Vec<(f32, f32)> {
    let camera = engine.camera();
    let viewport = engine.viewport();
    let view_proj = camera.proj(viewport.aspect()) * camera.view();
    let px = |key: LandmarkKey| {
        let clip = view_proj * engine.scene().body.landmark(key).extend(1.0);
        (
            (0.5 + 0.5 * clip.x / clip.w) * viewport.width_css,
            (0.5 - 0.5 * clip.y / clip.w) * viewport.height_css,
        )
    };
    let neck = px(LandmarkKey::NeckFront);
    let crotch = px(LandmarkKey::Crotch);
    let width = px(LandmarkKey::ShoulderL).0 - px(LandmarkKey::ShoulderR).0;
    (0..count)
        .map(|k| {
            let t = f32::from(k) / f32::from(count);
            let side = f32::from(k % 9) / 8.0 - 0.5;
            (
                neck.0 + (crotch.0 - neck.0) * t + side * width,
                neck.1 + (crotch.1 - neck.1) * t,
            )
        })
        .collect()
}

/// The margin dragged on the table (M2-T25).
fn margin(c: &mut Criterion) {
    let mut group = c.benchmark_group("scene");
    group.bench_function("margin_drag", |b| {
        let mut engine = golden_bodice();
        engine.set_clock(Some(now_ms));
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        settle(&mut engine);
        let view = engine.scene().pattern.view();
        let geometry = engine.pattern_geometry();
        let piece = &view.pieces[0];
        let edge = piece
            .edges
            .iter()
            .find(|e| e.kind == PatternEdgeKind::Seam)
            .expect("a seam on the front");
        // The middle of the stretch on the table, and the outward normal there.
        let point = |i: u32| {
            let i = 2 * i as usize;
            (
                piece.at_mm[0] + geometry[i],
                piece.at_mm[1] + geometry[i + 1],
            )
        };
        let mid = edge.span.offset + (edge.span.count - 1) / 2;
        let (from, to) = (point(mid), point(mid + 1));
        let len = (to.0 - from.0).hypot(to.1 - from.1);
        let out = (-(to.1 - from.1) / len, (to.0 - from.0) / len);
        let at = (f32::midpoint(from.0, to.0), f32::midpoint(from.1, to.1));
        let target = PatternTarget::Margin {
            piece: piece.id,
            curve: edge.curve,
        };
        let send = |engine: &mut Engine, phase, d: f32| {
            engine.submit(Command::PatternPointer {
                phase,
                gesture: GestureId(7),
                at_mm: [at.0 + d * out.0, at.1 + d * out.1],
                target,
            });
        };
        send(&mut engine, PointerPhase::Down, 5.0);
        engine.process();
        let flattens = engine.scene().pattern.flattens();
        let cuts = engine.scene().pattern.cut_lines();
        let mut i = 0_u32;
        b.iter(|| {
            i += 1;
            // 5 → 25 mm and back, a millimetre a frame.
            let k = i % 40;
            let d = if k < 20 { k } else { 40 - k };
            #[allow(clippy::cast_precision_loss)]
            send(&mut engine, PointerPhase::Move, 5.0 + d as f32 + 0.5);
            engine.process();
            black_box(engine.write_update_json());
        });
        send(&mut engine, PointerPhase::Up, 5.0);
        engine.process();
        // Guard: the cut line was drawn again, nothing was flattened.
        assert_eq!(engine.scene().pattern.flattens(), flattens);
        assert!(engine.scene().pattern.cut_lines() > cuts);
    });

    group.finish();
}

/// The export of the PDF (M2-T30).
fn export(c: &mut Criterion) {
    let mut group = c.benchmark_group("scene");
    group.bench_function("export_pdf", |b| {
        let mut engine = golden_bodice();
        engine.set_clock(Some(now_ms));
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        settle(&mut engine);
        let flattens = engine.scene().pattern.flattens();
        b.iter(|| {
            engine.submit(Command::ExportPdf {
                paper: Paper::A4,
                title: None,
                sizes: Box::default(),
            });
            engine.process();
            black_box(engine.write_update_json());
            black_box(engine.take_export().len())
        });
        // Guard: nothing was flattened again, and the PDF is there.
        assert_eq!(engine.scene().pattern.flattens(), flattens);
        engine.submit(Command::ExportPdf {
            paper: Paper::A4,
            title: None,
            sizes: Box::default(),
        });
        engine.process();
        assert!(engine.take_export().starts_with(b"%PDF-"));
    });
    group.finish();
}

/// `scene/ease_drag` and `scene/ease_drag_held`.
fn ease_drag(group: &mut BenchmarkGroup<'_, WallTime>) {
    for (name, garment) in [
        ("ease_drag", make_golden::Garment::Bodice.dir()),
        ("ease_drag_held", "pantaloni"),
    ] {
        group.bench_function(name, |b| {
            let mut engine = golden_garment(garment);
            engine.set_clock(Some(now_ms));
            engine.submit(Command::Edit {
                edit: Edit::SetEase { mm: 10.0 },
                gesture: None,
            });
            engine.submit(Command::SetMode {
                mode: Mode::Pattern,
            });
            settle(&mut engine);
            let gesture = GestureId(31);
            let mut i = 0_u16;
            b.iter(|| {
                // 5 to 15 mm and back, a tenth of a millimetre a frame.
                i = (i + 1) % 200;
                let k = if i < 100 { i } else { 200 - i };
                let mm = 5.0 + f32::from(k) / 10.0;
                engine.submit(Command::Edit {
                    edit: Edit::SetEase { mm },
                    gesture: Some(gesture),
                });
                engine.process();
                black_box(engine.write_update_json());
            });
            engine.submit(Command::EndGesture { gesture });
            // Guard: the field was never rebuilt (one form), and the table is done and whole.
            settle(&mut engine);
            let body = &engine.scene().body;
            assert!(body.on_ease() && !body.ease_field_behind());
            assert_eq!(body.waist_held(), name == "ease_drag_held");
            let view = engine.scene().pattern.view();
            assert_eq!(view.pieces.len(), 2);
            assert!(view.pieces.iter().all(|p| !p.stale && p.outline.count > 3));
        });
    }
}

/// The benchmarks of the table (M2-T18).
fn pattern(c: &mut Criterion) {
    let mut group = c.benchmark_group("scene");

    group.bench_function("pattern_update", |b| {
        let mut engine = golden_bodice();
        engine.set_clock(Some(now_ms));
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        settle(&mut engine);
        let (node, steps) = waist_node_steps(&engine, 12);
        let span = 2 * steps.len() - 2;
        let mut i = 0;
        let flattens = engine.scene().pattern.flattens();
        b.iter(|| {
            i = (i + 1) % span;
            let k = if i < steps.len() { i } else { span - i };
            lines::move_node(&mut engine, node, steps[k], 1);
            engine.process();
            black_box(engine.write_update_json());
        });
        // Guard: the front was flattened again, and the table is done and whole.
        settle(&mut engine);
        assert!(engine.scene().pattern.flattens() > flattens);
        let view = engine.scene().pattern.view();
        assert_eq!(view.pieces.len(), 2);
        assert!(view.pieces.iter().all(|p| !p.stale && p.outline.count > 3));
    });

    ease_drag(&mut group);

    group.bench_function("regen_20", |b| {
        let mut engine = Engine::new();
        let seeds = lines::torso_grid(&mut engine);
        engine.process();
        for seed in seeds.into_iter().take(20) {
            let id = engine.new_piece_id().expect("ids left");
            let edit = Edit::AddPiece {
                id,
                seed,
                name: Box::default(),
            };
            engine
                .apply_line_edit(edit, None, EditLabel::AddPiece)
                .expect("a piece");
        }
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        settle(&mut engine);
        assert_eq!(engine.scene().pattern.view().pieces.len(), 20);
        let mut i = 0_u32;
        b.iter(|| {
            i += 1;
            let flattens = engine.scene().pattern.flattens();
            engine.submit(Command::Edit {
                edit: Edit::SetMeasurement {
                    key: Measurement::Height,
                    value_mm: 1650.0 + f64::from(i % 2),
                },
                gesture: Some(GestureId(1)),
            });
            engine.process();
            // Guard: every piece was flattened anew, in this frame.
            assert_eq!(engine.scene().pattern.flattens(), flattens + 20);
            assert_eq!(engine.pattern_pending(), 0);
            black_box(engine.write_update_json());
        });
    });

    group.finish();
}

/// The fan of the hem of the skirt in four gores dragged (M3-T24, D59).
#[allow(clippy::too_many_lines)]
fn spread(c: &mut Criterion) {
    let mut group = c.benchmark_group("scene");
    group.bench_function("spread_drag", |b| {
        let mut engine = Engine::new();
        engine.submit(Command::LoadDocument {
            json: garments::document_json(garments::Kind::FourGores, false),
        });
        engine.process();
        engine.set_clock(Some(now_ms));
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        settle(&mut engine);
        let view = engine.scene().pattern.view();
        let front = view.pieces[0].id;
        let hem = view.pieces[0]
            .edges
            .iter()
            .find(|e| e.hem)
            .expect("the hem of the first gore")
            .curve;
        let along = view
            .pieces
            .iter()
            .filter(|p| p.edges.iter().any(|e| e.hem && e.curve == hem))
            .count();
        assert_eq!(along, 4, "four pieces along the hem");
        let edge = EdgeKey {
            piece: front,
            curve: hem,
        };
        // As the circle skirt of the plan (M3, 2.4): the hem lengthened to 500 mm, then
        // opened.
        engine.submit(Command::Edit {
            edit: Edit::SetCurveDrop {
                curve: hem,
                mm: 500.0,
            },
            gesture: Some(GestureId(4)),
        });
        engine.submit(Command::EndGesture {
            gesture: GestureId(4),
        });
        settle(&mut engine);
        let closed = margin_frame_ms(&mut engine, 100);
        engine
            .apply_line_edit(
                Edit::SetHemFan {
                    curve: hem,
                    deg: Some(60.0),
                },
                Some(GestureId(5)),
                EditLabel::SetSpread,
            )
            .expect("a fan");
        engine.submit(Command::EndGesture {
            gesture: GestureId(5),
        });
        settle(&mut engine);
        let refused = engine
            .scene()
            .pattern
            .view()
            .pieces
            .iter()
            .filter(|p| p.refused.is_some())
            .count();
        assert_eq!(refused, 0, "the four gores open to 60°");
        let opened = margin_frame_ms(&mut engine, 100);
        let points = |engine: &Engine| {
            let pattern = &engine.scene().pattern;
            (
                pattern.hemmed(front).map_or(0, |p| p.points.len()),
                pattern.opened(front).map_or(0, |p| p.points.len()),
            )
        };
        let (before, after) = points(&engine);
        println!(
            "scene/spread_drag: the first gore {before} → {after} points opened to 60°; a \
             margin dragged {closed:.3} ms closed, {opened:.3} ms opened"
        );
        let (at, dir) = spread_handle(&engine, edge);
        let target = PatternTarget::Spread {
            edge,
            end: EdgeEnd::Last,
        };
        let send = |engine: &mut Engine, phase, travel: f32| {
            engine.submit(Command::PatternPointer {
                phase,
                gesture: GestureId(7),
                at_mm: [at.0 + travel * dir.0, at.1 + travel * dir.1],
                target,
            });
        };
        send(&mut engine, PointerPhase::Down, 0.0);
        engine.process();
        let flattens = engine.scene().pattern.flattens();
        let cuts = engine.scene().pattern.cut_lines();
        let derived = engine.scene().pattern.fans_derived(front);
        let mut i = 0_u32;
        b.iter(|| {
            i += 1;
            // 10 → 110 mm out and back, 2.5 mm a frame.
            let k = i % 80;
            let d = if k < 40 { k } else { 80 - k };
            #[allow(clippy::cast_precision_loss)]
            send(&mut engine, PointerPhase::Move, 10.3 + 2.5 * d as f32);
            engine.process();
            black_box(engine.write_update_json());
        });
        send(&mut engine, PointerPhase::Up, 0.0);
        engine.process();
        // Guard: the four pieces opened again and cut, nothing flattened, back to the fan at
        // the `down` (the finger released where it went down).
        assert_eq!(engine.scene().pattern.flattens(), flattens);
        assert!(engine.scene().pattern.cut_lines() > cuts + 2 * u64::from(i));
        assert!(engine.scene().pattern.fans_derived(front) > derived + u64::from(i) / 2);
        assert_eq!(engine.document().edges.fan(hem), Some(60.0));
    });
    group.finish();
}

/// The handle at the last end of the stretches of the front along the line of `edge`, on the
/// table, and the direction of the edge there, outwards.
fn spread_handle(engine: &Engine, edge: EdgeKey) -> ((f32, f32), (f32, f32)) {
    let view = engine.scene().pattern.view();
    let geometry = engine.pattern_geometry();
    let piece = view
        .pieces
        .iter()
        .find(|p| p.id == edge.piece)
        .expect("on the table");
    let stretch = piece
        .edges
        .iter()
        .rfind(|e| e.curve == edge.curve && e.kind == PatternEdgeKind::Free)
        .expect("the hem");
    let last = (stretch.span.offset + stretch.span.count - 1) as usize;
    let point = |i: usize| {
        (
            piece.at_mm[0] + geometry[2 * i],
            piece.at_mm[1] + geometry[2 * i + 1],
        )
    };
    let (end, inner) = (point(last), point(last - 1));
    let len = (end.0 - inner.0).hypot(end.1 - inner.1);
    (end, ((end.0 - inner.0) / len, (end.1 - inner.1) / len))
}

/// Mean time of a frame of the margin of the first seam of the first piece dragged out and in
/// by a millimetre, over `frames` frames, ms: what a cut line of that piece costs.
fn margin_frame_ms(engine: &mut Engine, frames: u32) -> f64 {
    let view = engine.scene().pattern.view();
    let geometry = engine.pattern_geometry();
    let piece = &view.pieces[0];
    let edge = piece
        .edges
        .iter()
        .find(|e| e.kind == PatternEdgeKind::Seam)
        .expect("a seam");
    let point = |i: u32| {
        let i = 2 * i as usize;
        (
            piece.at_mm[0] + geometry[i],
            piece.at_mm[1] + geometry[i + 1],
        )
    };
    let mid = edge.span.offset + (edge.span.count - 1) / 2;
    let (from, to) = (point(mid), point(mid + 1));
    let len = (to.0 - from.0).hypot(to.1 - from.1);
    let out = (-(to.1 - from.1) / len, (to.0 - from.0) / len);
    let at = (f32::midpoint(from.0, to.0), f32::midpoint(from.1, to.1));
    let target = PatternTarget::Margin {
        piece: piece.id,
        curve: edge.curve,
    };
    let send = |engine: &mut Engine, phase, d: f32| {
        engine.submit(Command::PatternPointer {
            phase,
            gesture: GestureId(6),
            at_mm: [at.0 + d * out.0, at.1 + d * out.1],
            target,
        });
    };
    send(engine, PointerPhase::Down, 5.0);
    engine.process();
    let cuts = engine.scene().pattern.cut_lines();
    let start = std::time::Instant::now();
    for i in 0..frames {
        #[allow(clippy::cast_precision_loss)]
        send(engine, PointerPhase::Move, 5.5 + (i % 10) as f32);
        engine.process();
        black_box(engine.write_update_json());
    }
    let ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(frames);
    // Guard: the cut line drawn again in most frames (not when the step stays the same).
    assert!(engine.scene().pattern.cut_lines() > cuts + u64::from(frames / 2));
    // Back where it was: the drag leaves no step.
    send(engine, PointerPhase::Up, 5.0);
    engine.process();
    settle(engine);
    ms
}

/// The facts of the guide (M5-T01).
fn guide(c: &mut Criterion) {
    let mut group = c.benchmark_group("scene");
    group.bench_function("guide_update", |b| {
        let mut engine = golden_bodice();
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        settle(&mut engine);
        let mut guides = [GuideScene::new(), GuideScene::new()];
        let mut k = 0_usize;
        b.iter(|| {
            k += 1;
            let mirror_on = k % 2 == 1;
            let scene = engine.scene();
            let doc = engine.document();
            let guide = &mut guides[k % 2];
            guide.update(&GuideInput {
                body: &scene.body,
                mirror: mirror_on.then_some(&scene.mirror),
                curves: &scene.curves,
                paths: Paths::Changed,
                curves_pending: 0,
                pieces: &scene.pieces,
                doc_pieces: &doc.pieces,
                doc_edges: &doc.edges,
                settings_revision: 0,
                regions_needed: true,
                pattern: &scene.pattern,
                pattern_revision: 0,
                table_looked_at: true,
            });
            black_box(guide.take_changed());
        });
        // Guard: the iterations tested the references, and they see the bodice.
        for guide in guides.iter().filter(|g| g.tests() > 0) {
            assert!(guide.view().pieces > 0, "{:?}", guide.view());
            assert!(!guide.view().traced.is_empty(), "{:?}", guide.view());
        }
    });
    group.finish();
}

/// The abito of `tests/golden/` at size 44 in the body mode, with the clock of the frame loop,
/// no check of the sizes asked yet (no service engine).
fn abito_cold() -> Engine {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/golden/abito/project.json");
    let json = std::fs::read_to_string(&path).expect("the golden abito");
    let mut engine = Engine::new();
    engine.set_clock(Some(now_ms));
    engine.submit(Command::LoadDocument { json });
    settle(&mut engine);
    engine
}

/// The abito of `tests/golden/` at size 44 in the body mode, with the clock of the frame loop
/// and a check of the sizes done once (the service engine made).
fn abito_checked() -> Engine {
    let mut engine = abito_cold();
    engine.submit(Command::CheckSizes {});
    settle(&mut engine);
    assert_eq!(engine.sizes_view().checks.len(), 9);
    engine
}

/// The check of the abito again after a change of the ease: the duration of every update
/// until it is done, ms.
fn sizes_slices(engine: &mut Engine, k: u32, slices: &mut Vec<f64>) {
    let mm = if k.is_multiple_of(2) { 4.0 } else { 3.0 };
    engine.submit(Command::Edit {
        edit: Edit::SetEase { mm },
        gesture: None,
    });
    engine.submit(Command::CheckSizes {});
    engine.process();
    let _ = engine.write_update_json();
    slices.clear();
    while engine.sizes_view().running {
        let start = now_ms();
        engine.process();
        slices.push(now_ms() - start);
        let _ = engine.write_update_json();
    }
    assert_eq!(engine.sizes_view().checks.len(), 9);
}

/// The check of the nine sizes (M5-T08).
fn sizes(c: &mut Criterion) {
    let mut group = c.benchmark_group("scene");
    group.sample_size(10);
    let mut engine = abito_checked();
    let mut slices = Vec::new();
    let mut k = 0;
    group.bench_function("sizes_check", |b| {
        b.iter_custom(|iters| {
            let mut total = 0.0;
            for _ in 0..iters {
                k += 1;
                sizes_slices(&mut engine, k, &mut slices);
                total += slices.iter().sum::<f64>();
            }
            std::time::Duration::from_secs_f64(total / 1000.0)
        });
    });
    group.bench_function("sizes_check_slice", |b| {
        b.iter_custom(|iters| {
            let mut total = 0.0;
            for _ in 0..iters {
                k += 1;
                sizes_slices(&mut engine, k, &mut slices);
                total += slices.iter().copied().fold(0.0, f64::max);
            }
            std::time::Duration::from_secs_f64(total / 1000.0)
        });
    });
    group.finish();
}

/// The first check of the sizes of a session: the duration of every update from the one
/// that asks it, the service engine not made yet, to the one that brings the ninth size, ms.
fn first_sizes_slices(engine: &mut Engine, slices: &mut Vec<f64>) {
    engine.submit(Command::CheckSizes {});
    slices.clear();
    loop {
        let start = now_ms();
        engine.process();
        slices.push(now_ms() - start);
        let _ = engine.write_update_json();
        if !engine.sizes_view().running {
            break;
        }
    }
    assert_eq!(engine.sizes_view().checks.len(), 9);
}

/// The longest update of a check with ease whose service engine has no ease field yet: the
/// abito opened without ease (no field in the engine of the UI to share, D122) and checked
/// (the service engine made, its body without a field), then checked with ease. The first
/// field of the service body builds its tree in a slice of its own (D148). Only the second
/// check is measured, ms.
fn cold_ease_sizes_slice(slices: &mut Vec<f64>) -> f64 {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/golden/abito/project.json");
    let json = std::fs::read_to_string(&path).expect("the golden abito");
    let json = json.replace("\"easeMm\": 5.0", "\"easeMm\": 0.0");
    let mut engine = Engine::new();
    engine.set_clock(Some(now_ms));
    engine.submit(Command::LoadDocument { json });
    settle(&mut engine);
    assert!(
        engine.document().fit.ease_mm <= 0.0,
        "the abito without ease"
    );
    first_sizes_slices(&mut engine, slices);
    sizes_slices(&mut engine, 0, slices);
    slices.iter().copied().fold(0.0, f64::max)
}

/// The first check of the sizes of a session (M5-1 m8): its longest update, the service
/// engine made by it; and the longest update of a check that builds the first ease field of
/// the service body ([`cold_ease_sizes_slice`]): the larger of the two. A new engine of the
/// UI per iteration, made outside the measure.
fn sizes_first(c: &mut Criterion) {
    let mut group = c.benchmark_group("scene");
    group.sample_size(10);
    group.warm_up_time(std::time::Duration::from_millis(500));
    group.measurement_time(std::time::Duration::from_secs(1));
    let mut slices = Vec::new();
    group.bench_function("sizes_check_first", |b| {
        b.iter_custom(|iters| {
            let mut total = 0.0;
            for _ in 0..iters {
                let mut engine = abito_cold();
                first_sizes_slices(&mut engine, &mut slices);
                let first = slices.iter().copied().fold(0.0, f64::max);
                total += first.max(cold_ease_sizes_slice(&mut slices));
            }
            std::time::Duration::from_secs_f64(total / 1000.0)
        });
    });
    group.finish();
}

/// The export of three sizes nested, after the check (M5-T09).
fn export_sizes(c: &mut Criterion) {
    let mut group = c.benchmark_group("scene");
    let mut engine = abito_checked();
    let ask = |engine: &mut Engine| {
        engine.submit(Command::ExportPdf {
            paper: Paper::A4,
            title: None,
            sizes: Box::new(vec![42, 44, 46]),
        });
        engine.process();
    };
    group.bench_function("export_pdf_sizes3", |b| {
        b.iter(|| {
            ask(&mut engine);
            black_box(engine.write_update_json());
            black_box(engine.take_export().len())
        });
    });
    // Guard: the check stayed done and the PDF is there.
    let _ = engine.write_update_json();
    ask(&mut engine);
    assert!(!engine.sizes_view().running);
    assert!(engine.take_export().starts_with(b"%PDF-"));
    group.finish();
}

/// The plan of the one-shoulder dress from its sketch (M6-T04).
fn sketch_plan(c: &mut Criterion) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/sketches/abito-monospalla.json");
    let text = std::fs::read_to_string(&path).expect("the sketch of the dress");
    let sketch = mou_core::sketch::parse_answer(&text)
        .expect("a valid answer")
        .sketch
        .expect("a sketch");
    let mut engine = make_golden::engine_at_golden_size();
    let mut group = c.benchmark_group("scene");
    group.bench_function("sketch_plan", |b| {
        b.iter(|| black_box(engine.plan_sketch(black_box(&sketch)).is_ok()));
    });
    // Guard: the dress is planned whole.
    let plan = engine.plan_sketch(&sketch).expect("planned");
    assert_eq!(plan.pieces.len(), 4);
    group.finish();
}

/// The plan in slices of the sketches with the most work for one (review M6-a-1 M5, M6-a-2
/// m13): the longest slice of the two bands.
fn sketch_plan_worst(c: &mut Criterion) {
    let sketches = [
        make_sketches::banded_skirt(false),
        make_sketches::banded_skirt(true),
    ];
    let mut engine = make_golden::engine_at_golden_size();
    // Guards: the band is planned, its soft lines all drawn before they are refused.
    let plan = engine.plan_sketch(&sketches[0]).expect("planned");
    assert_eq!(plan.pieces.len(), 7);
    assert!(matches!(
        engine.plan_sketch(&sketches[1]),
        Err(mou_core::sketch::SketchProblem::Overlaps { .. })
    ));
    let mut group = c.benchmark_group("scene");
    group.bench_function("sketch_plan_worst", |b| {
        b.iter_custom(|iters| {
            let mut total = 0.0;
            for _ in 0..iters {
                let mut longest: f64 = 0.0;
                for sketch in &sketches {
                    let start = now_ms();
                    let mut job = engine.plan_sketch_start(sketch).expect("begun");
                    longest = longest.max(now_ms() - start);
                    loop {
                        let start = now_ms();
                        let done = engine.plan_sketch_step(sketch, &mut job);
                        longest = longest.max(now_ms() - start);
                        if let Some(done) = done {
                            black_box(done.is_ok());
                            break;
                        }
                    }
                }
                total += longest;
            }
            std::time::Duration::from_secs_f64(total / 1000.0)
        });
    });
    group.finish();
}

/// The verification of the one-shoulder dress from its sketch, the first of a session: the
/// duration of every update from the one that takes `drawSketch` to the one that accepts it,
/// ms.
fn sketch_slices(sketch: &str, slices: &mut Vec<f64>) {
    let mut engine = make_golden::engine_at_golden_size();
    engine.set_clock(Some(now_ms));
    settle(&mut engine);
    let _ = engine.write_update_json();
    engine.submit(Command::DrawSketch {
        json: sketch.into(),
        gesture: GestureId(1),
    });
    slices.clear();
    loop {
        let start = now_ms();
        engine.process();
        slices.push(now_ms() - start);
        let _ = engine.write_update_json();
        if engine.sketch_view().state != mou_core::update::SketchState::Checking {
            break;
        }
    }
    assert_eq!(
        engine.sketch_view().state,
        mou_core::update::SketchState::Accepted,
        "{:?}",
        engine.sketch_view().problems
    );
}

/// The verification of a sketch (M6-T05): the whole of it and its longest slice.
fn sketch_check(c: &mut Criterion) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/sketches/abito-monospalla.json");
    let sketch = std::fs::read_to_string(&path).expect("the sketch of the dress");
    let mut group = c.benchmark_group("scene");
    group.sample_size(10);
    group.warm_up_time(std::time::Duration::from_millis(500));
    group.measurement_time(std::time::Duration::from_secs(2));
    let mut slices = Vec::new();
    group.bench_function("sketch_check", |b| {
        b.iter_custom(|iters| {
            let mut total = 0.0;
            for _ in 0..iters {
                sketch_slices(&sketch, &mut slices);
                total += slices.iter().sum::<f64>();
            }
            std::time::Duration::from_secs_f64(total / 1000.0)
        });
    });
    group.bench_function("sketch_check_slice", |b| {
        b.iter_custom(|iters| {
            let mut total = 0.0;
            for _ in 0..iters {
                sketch_slices(&sketch, &mut slices);
                total += slices.iter().copied().fold(0.0, f64::max);
            }
            std::time::Duration::from_secs_f64(total / 1000.0)
        });
    });
    group.finish();
}

/// The garment of the one-shoulder dress put on the scene once its sketch is accepted
/// (M6-T06): the duration of every update from the one that accepts it (and puts it) to the
/// one after which the scene is settled, ms. The engine of the UI is in the table.
fn sketch_apply_slices(sketch: &str, slices: &mut Vec<f64>) {
    let mut engine = make_golden::engine_at_golden_size();
    engine.submit(Command::SetMode {
        mode: mou_core::Mode::Pattern,
    });
    engine.set_clock(Some(now_ms));
    settle(&mut engine);
    engine.submit(Command::DrawSketch {
        json: sketch.into(),
        gesture: GestureId(1),
    });
    let checking = |e: &Engine| e.sketch_view().state == mou_core::update::SketchState::Checking;
    engine.process();
    let _ = engine.write_update_json();
    // The slices of the check before the one that accepts are those of `scene/sketch_check`.
    slices.clear();
    loop {
        let start = now_ms();
        engine.process();
        let ms = now_ms() - start;
        let _ = engine.write_update_json();
        if !checking(&engine) || !slices.is_empty() {
            slices.push(ms);
        }
        if !checking(&engine) && !engine.garment_arriving() && slices.len() > 1 {
            break;
        }
    }
    assert_eq!(
        engine.sketch_preview(),
        Some(GestureId(1)),
        "the garment is shown"
    );
    assert_eq!(engine.scene().pattern.view().pieces.len(), 4);
}

/// The garment of an accepted sketch put on the scene (M6-T06): its longest update.
fn sketch_apply(c: &mut Criterion) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/sketches/abito-monospalla.json");
    let sketch = std::fs::read_to_string(&path).expect("the sketch of the dress");
    let mut group = c.benchmark_group("scene");
    group.sample_size(10);
    group.warm_up_time(std::time::Duration::from_millis(500));
    group.measurement_time(std::time::Duration::from_secs(2));
    let mut slices = Vec::new();
    group.bench_function("sketch_apply", |b| {
        b.iter_custom(|iters| {
            let mut total = 0.0;
            for _ in 0..iters {
                sketch_apply_slices(&sketch, &mut slices);
                total += slices.iter().copied().fold(0.0, f64::max);
            }
            std::time::Duration::from_secs_f64(total / 1000.0)
        });
    });
    group.finish();
}

/// What the taps of the centre back of the skirt with a flounce, let down, would take away
/// (`engine::losses`): the updates from the one that selects it to the one that knows, each in ms. The
/// buttons and the fold lay the piece again.
fn tap_losses_slices(engine: &mut Engine, slices: &mut Vec<f64>) {
    engine.submit(Command::Deselect {});
    settle(engine);
    let of = |e: &Engine| {
        let mut pieces = e.scene().pattern.view().pieces.iter();
        let back = |p: &&mou_core::PatternPieceView| {
            p.edges.iter().any(|e| e.curve == CurveId::CENTRE_BACK)
        };
        pieces.find(back).expect("the back").id
    };
    let piece = of(engine);
    let curve = CurveId::CENTRE_BACK;
    for phase in [PointerPhase::Down, PointerPhase::Up] {
        engine.submit(Command::PatternPointer {
            phase,
            gesture: GestureId(1),
            at_mm: [0.0, 0.0],
            target: PatternTarget::Edge { piece, curve },
        });
    }
    slices.clear();
    loop {
        let start = now_ms();
        engine.process();
        slices.push(now_ms() - start);
        let _ = engine.write_update_json();
        if !engine.losses_pending() {
            break;
        }
    }
    assert!(slices.len() > 1, "the piece is laid again");
    assert!(engine.interaction().losses.is_some(), "the flounce goes");
}

/// `scene/tap_losses`: the longest of those updates once the table on the side is made;
/// `scene/tap_losses_first`: the same for the first selection, which makes it.
fn tap_losses(c: &mut Criterion) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/golden/gonna-volant/project.json");
    let json = std::fs::read_to_string(&path).expect("the skirt with a flounce");
    let open = || {
        let mut engine = make_golden::engine_at_golden_size();
        engine.submit(Command::LoadDocument { json: json.clone() });
        engine.submit(Command::SetMode {
            mode: mou_core::Mode::Pattern,
        });
        settle(&mut engine);
        engine.set_clock(Some(now_ms));
        engine
    };
    let mut group = c.benchmark_group("scene");
    group.sample_size(10);
    group.warm_up_time(std::time::Duration::from_millis(500));
    group.measurement_time(std::time::Duration::from_secs(2));
    let mut slices = Vec::new();
    let longest = |slices: &[f64]| slices.iter().copied().fold(0.0, f64::max);
    let mut engine = open();
    tap_losses_slices(&mut engine, &mut slices);
    group.bench_function("tap_losses", |b| {
        b.iter_custom(|iters| {
            let mut total = 0.0;
            for _ in 0..iters {
                tap_losses_slices(&mut engine, &mut slices);
                total += longest(&slices);
            }
            std::time::Duration::from_secs_f64(total / 1000.0)
        });
    });
    println!(
        "{} updates, {:.1} ms",
        slices.len(),
        slices.iter().sum::<f64>()
    );
    group.bench_function("tap_losses_first", |b| {
        b.iter_custom(|iters| {
            let mut total = 0.0;
            for _ in 0..iters {
                tap_losses_slices(&mut open(), &mut slices);
                total += longest(&slices);
            }
            std::time::Duration::from_secs_f64(total / 1000.0)
        });
    });
    println!(
        "{} updates, {:.1} ms",
        slices.len(),
        slices.iter().sum::<f64>()
    );
    group.finish();
}

criterion_group!(
    benches,
    scene,
    pattern,
    margin,
    export,
    spread,
    guide,
    sizes,
    sizes_first,
    export_sizes,
    sketch_plan,
    sketch_plan_worst,
    sketch_check,
    sketch_apply,
    tap_losses
);
criterion_main!(benches);
