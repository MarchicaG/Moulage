//! The piece scene (M2-T10): the reference garments cut into their pieces at three sizes, the
//! pieces following a dragged line and a new size, twins, rings, regions that cannot be worn,
//! a line deleted under a piece, the cut waiting for stale curves, the problems of the curves.

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

// Also a module of `make_golden`, which keeps it private.
#[allow(clippy::duplicate_mod)]
#[path = "common/lines.rs"]
mod lines;

use std::sync::atomic::{AtomicU64, Ordering};

use glam::Vec3A;
use make_golden::{CHECK_SIZES, GOLDEN_SIZE, Garment, apply_size, golden_dir, replay};
use mou_core::scene::PieceTarget;
use mou_core::{
    Anchor, Command, CurveId, CurveKind, CurveProblem, Document, Edit, EditLabel, Engine,
    GestureId, LandmarkKey, Mode, NodeId, PieceId, PieceStatus, RefLineKey,
};
use mou_math::Ray;

fn document(garment: Garment) -> Document {
    let path = golden_dir().join(garment.dir()).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// A new engine with `garment` on the body of `size`, every curve exact and the cut made.
fn garment_at(garment: Garment, size: u32) -> Engine {
    let mut engine = Engine::new();
    replay(&mut engine, &document(garment));
    if size != GOLDEN_SIZE {
        apply_size(&mut engine, size, 50);
    }
    settle(&mut engine);
    engine
}

/// Frames until no curve is stale, then one more: the cut follows.
fn settle(engine: &mut Engine) {
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
}

fn status(engine: &Engine, id: PieceId) -> (PieceStatus, f64) {
    engine.scene().pieces.status(id)
}

fn piece_ids(engine: &Engine) -> Vec<PieceId> {
    engine.document().pieces.ids().to_vec()
}

/// The area of the body surface, mm².
fn body_area(engine: &Engine) -> f64 {
    let body = &engine.scene().body;
    let pos = body.positions();
    body.topology()
        .triangles()
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|v| pos[v as usize]);
            f64::from(0.5 * (b - a).cross(c - a).length())
        })
        .sum()
}

/// The point of the body hit by a horizontal ray at `x`, height `y`, from the front (or the
/// back).
fn seed(engine: &Engine, x: f32, y: f32, front: bool) -> Anchor {
    let z = if front { 1.0 } else { -1.0 };
    let ray = Ray::new(Vec3A::new(x, y, 1000.0 * z), Vec3A::new(0.0, 0.0, -z));
    let hit = engine
        .scene()
        .body
        .raycast(&ray, f32::INFINITY)
        .expect("the ray hits the body");
    mou_core::scene::anchor(hit.point)
}

/// A new piece with its seed where a horizontal ray at `x`, `y` hits the front (or the back).
fn add_piece(engine: &mut Engine, x: f32, y: f32, front: bool) -> PieceId {
    let seed = seed(engine, x, y, front);
    let id = engine.new_piece_id().expect("ids left");
    let edit = Edit::AddPiece {
        id,
        seed,
        name: Box::default(),
    };
    engine
        .apply_line_edit(edit, None, EditLabel::AddPiece)
        .expect("a valid piece");
    id
}

#[test]
fn reference_garments_cut_into_two_pieces_at_three_sizes() {
    for garment in Garment::ALL {
        let mut previous: Option<Vec<f64>> = None;
        for size in CHECK_SIZES {
            let engine = garment_at(garment, size);
            let ids = piece_ids(&engine);
            assert_eq!(ids.len(), 2, "{garment:?} {size}");
            let areas: Vec<f64> = ids
                .iter()
                .map(|&id| {
                    let (s, area) = status(&engine, id);
                    assert_eq!(s, PieceStatus::Ok, "{garment:?} {size}: piece {}", id.0);
                    area
                })
                .collect();
            println!("{garment:?} {size}: areas {areas:?} mm²");
            // Half a front or a back of a bodice or a skirt: a few dm².
            for &area in &areas {
                assert!(
                    (30_000.0..200_000.0).contains(&area),
                    "{garment:?} {size}: {area} mm²"
                );
            }
            // The cut keeps the surface: the regions add up to the body.
            let scene = &engine.scene().pieces;
            let total: f64 = scene.region_areas().sum();
            let body = body_area(&engine);
            assert!(
                (total - body).abs() <= 1e-4 * body,
                "{garment:?} {size}: regions {total} mm², body {body} mm²"
            );
            // Front and back are two of the regions, and much less than the body.
            let pieces: f64 = areas.iter().sum();
            assert!(pieces < 0.25 * body, "{garment:?} {size}");
            // No line has a problem.
            for curve in engine.document().lines.curve_ids() {
                assert_eq!(scene.problem(*curve), None, "{garment:?} {size}: {curve:?}");
            }
            if let Some(previous) = &previous {
                for (a, b) in previous.iter().zip(&areas) {
                    assert!(b > a, "{garment:?} {size}: the pieces grow with the size");
                }
            }
            previous = Some(areas);
        }
    }
}

/// The id of the curve of `garment` that is the `index`-th in document order.
fn curve(engine: &Engine, index: usize) -> CurveId {
    engine.document().lines.curve_ids()[index]
}

/// The bodice without its pieces.
fn bare_bodice() -> Engine {
    let mut doc = document(Garment::Bodice);
    doc.pieces = mou_core::Pieces::default();
    let mut engine = Engine::new();
    replay(&mut engine, &doc);
    settle(&mut engine);
    engine
}

fn landmark(engine: &Engine, key: LandmarkKey) -> Vec3A {
    engine.scene().body.landmark(key)
}

#[test]
fn pieces_follow_a_dragged_line() {
    let mut engine = garment_at(Garment::Bodice, GOLDEN_SIZE);
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    let [front, back] = piece_ids(&engine)[..] else {
        panic!("two pieces")
    };
    // A node of the waist on the front, away from the centre and the darts: down by 2 mm a
    // frame.
    let waist = curve(&engine, 4);
    let body = &engine.scene().body;
    let surface = body.surface();
    let darts: Vec<_> = [7, 8]
        .iter()
        .flat_map(|&k| engine.document().lines.curve_at(k).nodes.to_vec())
        .collect();
    let (node, start) = engine
        .document()
        .lines
        .curve(waist)
        .expect("the waist")
        .nodes
        .iter()
        .filter(|n| !darts.contains(n))
        .map(|&n| {
            let at = engine.document().lines.node(n).expect("a node");
            let p = body
                .surface_point(at)
                .expect("on the body")
                .position(surface.topo, surface.pos);
            (n, p)
        })
        .find(|(_, p)| p.z > 0.0 && (30.0..60.0).contains(&p.x))
        .expect("a node of the waist on the front");
    let mut area = status(&engine, front).1;
    let back_ok = status(&engine, back);
    for k in 1..=6_u8 {
        let cuts = engine.scene().pieces.cuts();
        let revision = engine.scene().pieces.draw().revision();
        let at = seed(&engine, start.x, start.y - 2.0 * f32::from(k), true);
        lines::move_node(&mut engine, node, at, 900);
        engine.process();
        assert_eq!(engine.curves_pending(), 0);
        assert_eq!(engine.scene().pieces.cuts(), cuts + 1, "cut again at once");
        assert_ne!(engine.scene().pieces.draw().revision(), revision, "redrawn");
        let (s, a) = status(&engine, front);
        assert_eq!(s, PieceStatus::Ok);
        assert!(
            a > area,
            "frame {k}: the front grows down, {a} after {area}"
        );
        area = a;
        assert_eq!(status(&engine, back).0, back_ok.0);
    }
    // The draw holds both pieces, in their colours, at the faint alpha of the lines mode.
    let draw = engine.scene().pieces.draw();
    assert_ne!(draw.indices.len(), 0);
    assert_eq!(draw.positions.len(), draw.colors.len());
    let faint = mou_core::theme::unorm(front.color_linear(), mou_core::theme::PIECE_ALPHA_FAINT);
    assert!(draw.colors.contains(&faint));
    assert!(
        draw.indices
            .iter()
            .all(|&i| (i as usize) < draw.positions.len())
    );
}

#[test]
fn twins_part_when_a_line_separates_them() {
    let mut engine = bare_bodice();
    let apex = landmark(&engine, LandmarkKey::BustApexL);
    let upper = add_piece(&mut engine, 60.0, apex.y + 70.0, true);
    let lower = add_piece(&mut engine, 60.0, apex.y - 70.0, true);
    settle(&mut engine);
    assert_eq!(status(&engine, upper).0, PieceStatus::Ok);
    assert_eq!(
        status(&engine, lower),
        (PieceStatus::Twin { of: upper }, 0.0)
    );
    let whole = status(&engine, upper).1;

    // A line around the body at the bust: one region above, one below.
    lines::girth(&mut engine, RefLineKey::Bust, 8);
    settle(&mut engine);
    let (s_upper, a_upper) = status(&engine, upper);
    let (s_lower, a_lower) = status(&engine, lower);
    assert_eq!((s_upper, s_lower), (PieceStatus::Ok, PieceStatus::Ok));
    assert!(
        (a_upper + a_lower - whole).abs() < 1e-3 * whole,
        "the two halves make the whole: {a_upper} + {a_lower} vs {whole}"
    );

    // Undone: twins again.
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(status(&engine, lower).0, PieceStatus::Twin { of: upper });
}

#[test]
fn a_ring_is_not_a_disc_and_the_rest_is_not_wearable() {
    let mut engine = Engine::new();
    // Lines on both halves: the mirror off (M3-T15).
    make_golden::mirror_off(&mut engine);
    lines::girth(&mut engine, RefLineKey::Bust, 6);
    lines::girth(&mut engine, RefLineKey::Waist, 6);
    settle(&mut engine);
    let bust = landmark(&engine, LandmarkKey::BustApexL).y;
    let waist = landmark(&engine, LandmarkKey::WaistFront).y;
    let ring = add_piece(&mut engine, 60.0, f32::midpoint(bust, waist), true);
    let above = add_piece(&mut engine, 60.0, bust + 80.0, true);
    let below = add_piece(&mut engine, 60.0, waist - 80.0, false);
    let ring_back = add_piece(&mut engine, -40.0, f32::midpoint(bust, waist), false);
    settle(&mut engine);
    assert_eq!(status(&engine, ring), (PieceStatus::NotDisk, 0.0));
    assert_eq!(status(&engine, above), (PieceStatus::NotWearable, 0.0));
    assert_eq!(status(&engine, below), (PieceStatus::NotWearable, 0.0));
    assert_eq!(status(&engine, ring_back).0, PieceStatus::Twin { of: ring });
    // Nothing is drawn: no piece is active.
    assert_eq!(engine.scene().pieces.draw().indices.len(), 0);

    // The update carries the statuses.
    let json = engine.write_update_json().expect("an update").to_owned();
    let update: mou_core::UiUpdate = serde_json::from_str(&json).expect("valid JSON");
    let view = update.pieces.expect("the pieces section");
    assert_eq!(view.pieces[0].status, PieceStatus::NotDisk);
    assert_eq!(view.pieces[3].status, PieceStatus::Twin { of: ring });
}

#[test]
fn deleting_a_line_opens_the_pieces_and_undo_closes_them() {
    let mut engine = garment_at(Garment::Bodice, GOLDEN_SIZE);
    let [front, back] = piece_ids(&engine)[..] else {
        panic!("two pieces")
    };
    let waist = curve(&engine, 4);
    engine
        .apply_line_edit(
            Edit::RemoveCurve { id: waist },
            Some(GestureId(5)),
            EditLabel::DeleteLine,
        )
        .expect("the waist goes");
    engine.submit(Command::EndGesture {
        gesture: GestureId(5),
    });
    settle(&mut engine);
    // Front and back join the rest of the body, with the head and the feet.
    assert_eq!(status(&engine, front), (PieceStatus::NotWearable, 0.0));
    assert_eq!(
        status(&engine, back),
        (PieceStatus::Twin { of: front }, 0.0)
    );
    assert_eq!(engine.scene().pieces.draw().indices.len(), 0);

    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(status(&engine, front).0, PieceStatus::Ok);
    assert_eq!(status(&engine, back).0, PieceStatus::Ok);
}

static NOW_MS: AtomicU64 = AtomicU64::new(0);

/// A clock that jumps 10 ms at every reading: every update is over the cap of the curves at
/// once and evaluates one stale curve.
fn slow_clock() -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let ms = NOW_MS.fetch_add(10, Ordering::Relaxed) as f64;
    ms
}

#[test]
fn no_cut_while_curves_are_stale() {
    let mut engine = garment_at(Garment::Bodice, GOLDEN_SIZE);
    let [front, back] = piece_ids(&engine)[..] else {
        panic!("two pieces")
    };
    engine.set_clock(Some(slow_clock));
    let cuts = engine.scene().pieces.cuts();
    let area = status(&engine, front).1;
    let revision = engine.scene().pieces.draw().revision();
    engine.submit(Command::ApplySize {
        size: 54,
        gesture: GestureId(70),
    });
    engine.process();
    assert!(engine.curves_pending() > 1, "the curves wait for the cap");
    // The pieces of the previous cut, on the new body.
    assert_eq!(engine.scene().pieces.cuts(), cuts);
    assert_ne!(engine.scene().pieces.draw().revision(), revision);
    let (s, a) = status(&engine, front);
    assert_eq!(s, PieceStatus::Ok);
    assert!(a > area, "the front follows the body: {a} after {area}");
    let mut frames = 1;
    while engine.curves_pending() > 0 {
        assert_eq!(engine.scene().pieces.cuts(), cuts, "frame {frames}");
        assert_eq!(status(&engine, back).0, PieceStatus::Ok);
        engine.process();
        frames += 1;
    }
    assert!(frames > 2);
    // The last stale curve became exact in this update: cut once, then never again.
    assert_eq!(engine.scene().pieces.cuts(), cuts + 1);
    engine.process();
    assert_eq!(engine.scene().pieces.cuts(), cuts + 1);
    assert_eq!(status(&engine, front).0, PieceStatus::Ok);
}

#[test]
fn a_new_size_keeps_the_pieces_and_their_regions() {
    let mut engine = garment_at(Garment::Skirt, GOLDEN_SIZE);
    let ids = piece_ids(&engine);
    let regions = engine.scene().pieces.region_areas().len();
    let area =
        |engine: &Engine| -> Vec<f64> { ids.iter().map(|&id| status(engine, id).1).collect() };
    let at_44 = area(&engine);
    for (size, gesture, grows) in [(54, 80, true), (38, 81, false)] {
        apply_size(&mut engine, size, gesture);
        settle(&mut engine);
        assert_eq!(
            engine.scene().pieces.region_areas().len(),
            regions,
            "{size}"
        );
        for (&id, (now, before)) in ids.iter().zip(area(&engine).iter().zip(&at_44)) {
            assert_eq!(status(&engine, id).0, PieceStatus::Ok, "{size}");
            assert_eq!(now > before, grows, "{size}: {now} vs {before}");
        }
    }
}

#[test]
fn curves_that_cannot_cut_have_a_problem_and_do_not_cut() {
    let mut engine = Engine::new();
    // Lines on both halves: the mirror off (M3-T15).
    make_golden::mirror_off(&mut engine);
    engine.submit(Command::SetMode { mode: Mode::Pieces });
    let p = |engine: &Engine, x: f32, y: f32| seed(engine, x, y, true);
    // A closed line that crosses itself, a figure of eight: top left, bottom right, bottom
    // left, top right.
    let corners = [
        p(&engine, -80.0, 1200.0),
        p(&engine, 80.0, 1100.0),
        p(&engine, -80.0, 1100.0),
        p(&engine, 80.0, 1200.0),
    ];
    let (crossed, _) = lines::add_curve(&mut engine, CurveKind::Geodesic, &corners, true);
    // A closed line that does cut: a ring around the waist.
    let (ring, _) = lines::girth(&mut engine, RefLineKey::Waist, 6);
    settle(&mut engine);
    let scene = &engine.scene().pieces;
    assert_eq!(scene.problem(crossed), Some(CurveProblem::SelfContact));
    assert_eq!(scene.problem(ring), None);
    // Only the ring cuts: above and below it.
    assert_eq!(scene.region_areas().len(), 2);
    let json = engine.write_update_json().expect("an update").to_owned();
    let update: mou_core::UiUpdate = serde_json::from_str(&json).expect("valid JSON");
    let curves = update.lines.expect("the lines section").curves;
    assert_eq!(curves[0].problem, Some(CurveProblem::SelfContact));
    assert_eq!(curves[1].problem, None);

    // Removed: no problem, and the lines section says so.
    engine
        .apply_line_edit(
            Edit::RemoveCurve { id: crossed },
            None,
            EditLabel::DeleteLine,
        )
        .expect("removed");
    settle(&mut engine);
    assert_eq!(engine.scene().pieces.problem(crossed), None);
    let json = engine.write_update_json().expect("an update").to_owned();
    let update: mou_core::UiUpdate = serde_json::from_str(&json).expect("valid JSON");
    let curves = update.lines.expect("the lines section").curves;
    assert_eq!(curves.len(), 1);
    assert_eq!(curves[0].problem, None);
}

/// The anchor where a ray from `from` towards `to`, extended, first hits the body.
fn hit_towards(engine: &Engine, from: Vec3A, to: Vec3A) -> Anchor {
    let ray = Ray::new(from, (to - from).normalize());
    let hit = engine
        .scene()
        .body
        .raycast(&ray, f32::INFINITY)
        .expect("the ray hits the body");
    mou_core::scene::anchor(hit.point)
}

/// A closed geodesic through eight points on a circle of `radius` mm around `(x, y)`, seen
/// from the front (or the back); returns it and the anchor at the centre.
fn small_ring(engine: &mut Engine, x: f32, y: f32, radius: f32, front: bool) -> Anchor {
    let anchors: Vec<Anchor> = (0..8_u8)
        .map(|k| {
            let a = f32::from(k) * std::f32::consts::FRAC_PI_4;
            seed(engine, x + radius * a.cos(), y + radius * a.sin(), front)
        })
        .collect();
    lines::add_curve(engine, CurveKind::Geodesic, &anchors, true);
    seed(engine, x, y, front)
}

/// What the piece tool does at `at`, as of the last update.
fn target(engine: &Engine, at: Anchor) -> PieceTarget {
    let point = engine.scene().body.surface_point(at).expect("on the body");
    engine.scene().pieces.target(point)
}

#[test]
fn a_small_piece_on_the_head_is_not_wearable() {
    let mut engine = Engine::new();
    // Lines on both halves: the mirror off (M3-T15).
    make_golden::mirror_off(&mut engine);
    engine.submit(Command::SetMode { mode: Mode::Pieces });
    settle(&mut engine);
    let neck = landmark(&engine, LandmarkKey::NeckFront).y;
    let top = engine.scene().body.bounds().max.y;
    // On the cheek and on the nape: radius 8 mm, a few hundred mm², all of it head.
    let face = small_ring(
        &mut engine,
        30.0,
        f32::midpoint(neck, top) + 40.0,
        8.0,
        true,
    );
    let nape = small_ring(&mut engine, 0.0, f32::midpoint(neck, top), 8.0, false);
    settle(&mut engine);
    assert_eq!(target(&engine, face), PieceTarget::NotWearable);
    assert_eq!(target(&engine, nape), PieceTarget::NotWearable);
    for at in [face, nape] {
        let id = engine.new_piece_id().expect("ids left");
        let edit = Edit::AddPiece {
            id,
            seed: at,
            name: Box::default(),
        };
        engine
            .apply_line_edit(edit, None, EditLabel::AddPiece)
            .expect("a valid piece");
        settle(&mut engine);
        assert_eq!(status(&engine, id), (PieceStatus::NotWearable, 0.0));
    }
    let areas: Vec<f64> = engine.scene().pieces.region_areas().collect();
    assert!(
        areas.iter().filter(|&&a| a < 1000.0).count() == 2,
        "two small regions: {areas:?}"
    );
}

/// The position of node `id` on the current body.
fn node_at(engine: &Engine, id: NodeId) -> Vec3A {
    let body = &engine.scene().body;
    let surface = body.surface();
    let at = engine.document().lines.node(id).expect("a node");
    body.surface_point(at)
        .expect("on the body")
        .position(surface.topo, surface.pos)
}

/// The node of `nodes` that minimises `key`.
fn node_by(engine: &Engine, nodes: &[NodeId], key: impl Fn(Vec3A) -> f32) -> NodeId {
    *nodes
        .iter()
        .min_by(|&&a, &&b| key(node_at(engine, a)).total_cmp(&key(node_at(engine, b))))
        .expect("nodes")
}

/// A taut curve between two existing nodes.
fn join(engine: &mut Engine, a: NodeId, b: NodeId) {
    let id = engine.new_curve_id().expect("ids left");
    let edit = Edit::AddCurve {
        id,
        kind: CurveKind::Geodesic,
        nodes: vec![a, b],
    };
    engine
        .apply_line_edit(edit, None, EditLabel::DrawLine)
        .expect("a valid curve");
}

/// A whole bodice in one piece, front and back, with its neckline `raise_mm` above the neck
/// base: neckline, waist and armholes, opened along the centre back and the two side seams.
/// Returns the piece.
fn whole_bodice(engine: &mut Engine, raise_mm: f32) -> PieceId {
    // The neckline: the neck base raised, each point hit from outside towards the axis of
    // the neck.
    let ring: Vec<Vec3A> = engine
        .scene()
        .body
        .ref_line(RefLineKey::NeckBase)
        .points
        .to_vec();
    #[allow(clippy::cast_precision_loss)]
    let centre = ring.iter().copied().sum::<Vec3A>() / ring.len() as f32;
    let anchors: Vec<Anchor> = (0..12)
        .map(|k| {
            let p = ring[k * ring.len() / 12] + Vec3A::new(0.0, raise_mm, 0.0);
            let axis = Vec3A::new(centre.x, p.y, centre.z);
            hit_towards(engine, axis + (p - axis) * 3.0, axis)
        })
        .collect();
    let (_, neck) = lines::add_curve(engine, CurveKind::Spline, &anchors, true);
    let (_, waist) = lines::girth(engine, RefLineKey::Waist, 12);
    let neck_back = node_by(engine, &neck, |p| p.z + p.x.abs());
    let waist_back = node_by(engine, &waist, |p| p.z + p.x.abs());
    join(engine, neck_back, waist_back);
    for (key, sign) in [(RefLineKey::ArmholeL, 1.0), (RefLineKey::ArmholeR, -1.0)] {
        let (_, armhole) = lines::girth(engine, key, 8);
        let underarm = node_by(engine, &armhole, |p| p.y);
        let at = node_at(engine, underarm);
        let side = node_by(engine, &waist, |p| {
            (p.x * sign - at.x * sign).abs() + p.z.abs() - p.x * sign
        });
        join(engine, underarm, side);
    }
    settle(engine);
    let apex = landmark(engine, LandmarkKey::BustApexL);
    let bodice = add_piece(engine, apex.x, apex.y, true);
    settle(engine);
    bodice
}

#[test]
fn a_neckline_a_little_above_the_neck_base_is_wearable() {
    // On the neck base, 8 and 10 mm above it (1 200 to 1 800 mm² of head under the line, over
    // the absolute tolerance of the first version), and a high collar.
    for (raise_mm, wearable) in [(0.0, true), (8.0, true), (10.0, true), (40.0, false)] {
        let mut engine = Engine::new();
        let bodice = whole_bodice(&mut engine, raise_mm);
        for &c in engine.document().lines.curve_ids() {
            assert_eq!(engine.scene().pieces.problem(c), None, "{raise_mm} mm");
        }
        let (s, area) = status(&engine, bodice);
        let expected = if wearable {
            PieceStatus::Ok
        } else {
            PieceStatus::NotWearable
        };
        assert_eq!(s, expected, "neckline {raise_mm} mm above the neck base");
        if wearable {
            // The whole bodice, front and back.
            assert!(area > 100_000.0, "{raise_mm} mm: {area} mm²");
        }
    }
}

#[test]
fn the_mesh_is_the_cut_of_the_current_paths_or_none() {
    let mut engine = Engine::new();
    // Lines on both halves: the mirror off (M3-T15).
    make_golden::mirror_off(&mut engine);
    lines::girth(&mut engine, RefLineKey::Waist, 6);
    let (_, bust) = lines::girth(&mut engine, RefLineKey::Bust, 6);
    engine.submit(Command::SetMode { mode: Mode::Pieces });
    settle(&mut engine);
    let cuts = engine.scene().pieces.cuts();
    assert!(engine.scene().pieces.mesh().is_some());
    assert_eq!(engine.scene().pieces.region_areas().len(), 3);

    // In the lines mode, without pieces, a line moves: no cut, and no mesh.
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    assert!(engine.scene().pieces.mesh().is_some(), "same paths");
    let apex = landmark(&engine, LandmarkKey::BustApexL);
    let at = seed(&engine, apex.x, apex.y + 30.0, true);
    lines::move_node(&mut engine, bust[1], at, 300);
    settle(&mut engine);
    assert_eq!(engine.scene().pieces.cuts(), cuts);
    assert!(engine.scene().pieces.mesh().is_none());
    assert_eq!(engine.scene().pieces.region_areas().len(), 0);

    // Back in the pieces mode: cut again.
    engine.submit(Command::SetMode { mode: Mode::Pieces });
    settle(&mut engine);
    assert_eq!(engine.scene().pieces.cuts(), cuts + 1);
    assert!(engine.scene().pieces.mesh().is_some());

    // With a piece (a ring between bust and waist), while the curves of a new size are
    // stale: the old regions hold the piece, but there is no mesh.
    let piece = add_piece(&mut engine, 60.0, apex.y - 60.0, true);
    settle(&mut engine);
    assert_eq!(status(&engine, piece).0, PieceStatus::NotDisk);
    engine.set_clock(Some(slow_clock));
    engine.submit(Command::ApplySize {
        size: 54,
        gesture: GestureId(301),
    });
    engine.process();
    assert!(engine.curves_pending() > 0);
    assert!(engine.scene().pieces.mesh().is_none());
    assert_eq!(status(&engine, piece).0, PieceStatus::NotDisk);
    settle(&mut engine);
    assert!(engine.scene().pieces.mesh().is_some());
}

#[test]
fn a_new_body_unseen_does_not_move_the_cut_mesh() {
    // No lines: the cut is the whole body, the same paths at every size.
    let mut engine = Engine::new();
    engine.submit(Command::SetMode { mode: Mode::Pieces });
    settle(&mut engine);
    let body = body_area(&engine);
    let regions: f64 = engine.scene().pieces.region_areas().sum();
    assert!((regions - body).abs() < 1e-4 * body);
    engine.submit(Command::SetMode { mode: Mode::Body });
    settle(&mut engine);
    let revision = engine.scene().pieces.draw().revision();
    apply_size(&mut engine, 54, 400);
    settle(&mut engine);
    // Nobody looks at the regions: nothing is recomputed, and no areas of the old body.
    assert_eq!(engine.scene().pieces.draw().revision(), revision);
    assert_eq!(engine.scene().pieces.region_areas().len(), 0);
    engine.submit(Command::SetMode { mode: Mode::Pieces });
    settle(&mut engine);
    let body = body_area(&engine);
    let regions: f64 = engine.scene().pieces.region_areas().sum();
    assert!((regions - body).abs() < 1e-4 * body, "{regions} vs {body}");
}

/// The cut measures on the body it is made on (the length of every arc, the turn of a line
/// at its nodes): with the mirror on and no lines the middle line cuts along the same path at
/// every size, and the mesh after a new size is that of a new engine on that body, bit for
/// bit (the proptest of `tool_edit.rs` found it as `[Mode(Pieces), Undo, Undo, Size(38)]`:
/// the lengths of the centres stayed those of the 44).
#[test]
fn a_new_size_cuts_the_middle_line_again_as_a_new_engine() {
    let mut engine = Engine::new();
    assert!(
        engine.document().symmetry,
        "a new project has the mirror on"
    );
    engine.submit(Command::SetMode { mode: Mode::Pieces });
    settle(&mut engine);
    let before: Vec<f64> = engine
        .scene()
        .pieces
        .mesh()
        .expect("a cut")
        .arcs
        .iter()
        .map(|a| a.length_mm)
        .collect();
    assert_eq!(before.len(), 2, "the two centres");
    for (size, gesture) in [(38, 410), (54, 411)] {
        apply_size(&mut engine, size, gesture);
        settle(&mut engine);
        let mut fresh = Engine::new();
        apply_size(&mut fresh, size, 1);
        fresh.submit(Command::SetMode { mode: Mode::Pieces });
        settle(&mut fresh);
        let (now, new) = (engine.scene().pieces.mesh(), fresh.scene().pieces.mesh());
        assert!(
            now.is_some() && now == new,
            "{size}: the cut of a new engine"
        );
        let lengths: Vec<f64> = new
            .expect("a cut")
            .arcs
            .iter()
            .map(|a| a.length_mm)
            .collect();
        assert!(
            lengths
                .iter()
                .zip(&before)
                .all(|(a, b)| (a - b).abs() > 1.0),
            "{size}: the centres measured on this body: {lengths:?} vs {before:?}"
        );
    }
}

/// The segments of the draw list in `colour`, and its discs (`a == b`) in `colour`.
// A disc is a segment whose ends are the same bits.
#[allow(clippy::float_cmp)]
fn drawn_in(engine: &Engine, colour: [u8; 4]) -> (usize, usize) {
    let segs = &engine.scene().draw.segs;
    let lines = segs
        .iter()
        .filter(|s| s.color == colour && s.a != s.b)
        .count();
    let discs = segs
        .iter()
        .filter(|s| s.color == colour && s.a == s.b)
        .count();
    (lines, discs)
}

/// A closed taut line that crosses itself, a figure of eight on the front of the waist.
fn figure_of_eight(engine: &mut Engine) -> (CurveId, Vec<NodeId>) {
    let p = |engine: &Engine, x: f32, y: f32| seed(engine, x, y, true);
    let corners = [
        p(engine, -80.0, 1200.0),
        p(engine, 80.0, 1100.0),
        p(engine, -80.0, 1100.0),
        p(engine, 80.0, 1200.0),
    ];
    lines::add_curve(engine, CurveKind::Geodesic, &corners, true)
}

// A disc is a segment whose ends are the same bits.
#[allow(clippy::float_cmp)]
#[test]
fn a_line_that_does_not_cut_is_marked_on_the_body_in_every_mode() {
    let warning = mou_core::theme::unorm(mou_core::theme::WARNING, 1.0);
    let accent = mou_core::theme::unorm(mou_core::theme::ACCENT, 1.0);
    let mut engine = Engine::new();
    lines::girth(&mut engine, RefLineKey::Bust, 6);
    lines::girth(&mut engine, RefLineKey::Waist, 6);
    let (crossed, crossed_nodes) = figure_of_eight(&mut engine);
    settle(&mut engine);
    // No pieces, never in the pieces mode: no cut, no warning.
    assert_eq!(engine.scene().pieces.cuts(), 0);
    assert_eq!(drawn_in(&engine, warning), (0, 0));

    engine.submit(Command::SetMode { mode: Mode::Pieces });
    settle(&mut engine);
    assert_eq!(
        engine.scene().pieces.problem(crossed),
        Some(CurveProblem::SelfContact)
    );
    let warnings = engine.scene().pieces.warnings();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].at.is_some(), "the overlay tells where");
    let segments = engine
        .scene()
        .curves
        .get(crossed)
        .expect("the curve")
        .polyline()
        .points
        .len();
    // The whole line in the warning colour, and the mark with its light centre.
    assert_eq!(drawn_in(&engine, warning), (segments, 1));
    let mark = engine
        .scene()
        .draw
        .segs
        .iter()
        .find(|s| s.color == warning && s.a == s.b)
        .expect("the mark");
    assert_eq!(mark.width_px, mou_core::theme::WARNING_MARK_WIDTH_PX);

    // The warning selects its line: lit over a halo, in every mode.
    engine.submit(Command::SelectCurve { id: crossed });
    engine.process();
    assert_eq!(
        engine.interaction().selection,
        Some(mou_core::SelectionView::Curve {
            id: crossed,
            kind: CurveKind::Geodesic
        })
    );
    let halo = engine
        .scene()
        .draw
        .segs
        .iter()
        .filter(|s| s.color == accent && s.width_px == mou_core::theme::WARNING_SELECTED_HALO_PX)
        .count();
    assert_eq!(halo, segments);
    assert_eq!(drawn_in(&engine, warning), (segments, 1));
    engine.submit(Command::SelectCurve { id: CurveId(999) });
    engine.process();
    let json = engine.write_update_json().expect("an update").to_owned();
    assert!(json.contains("unknownId"), "{json}");

    // With a piece, the lines mode keeps the warnings up to date.
    let bust = landmark(&engine, LandmarkKey::BustApexL).y;
    let waist = landmark(&engine, LandmarkKey::WaistFront).y;
    add_piece(&mut engine, 60.0, f32::midpoint(bust, waist), true);
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    assert_eq!(drawn_in(&engine, warning), (segments, 1));
    // Untangled: the bottom left corner goes right, between the two right ones; the line
    // becomes a loop that does not cross.
    let at = seed(&engine, 90.0, 1150.0, true);
    lines::move_node(&mut engine, crossed_nodes[2], at, 500);
    settle(&mut engine);
    assert_eq!(engine.scene().pieces.problem(crossed), None);
    assert_eq!(drawn_in(&engine, warning), (0, 0));
    let json = engine.write_update_json().expect("an update").to_owned();
    let update: mou_core::UiUpdate = serde_json::from_str(&json).expect("valid JSON");
    let curves = update.lines.expect("the lines section").curves;
    assert!(curves.iter().all(|c| c.problem.is_none()));
}

#[test]
fn without_pieces_the_lines_mode_drops_the_warnings_of_old_paths() {
    let warning = mou_core::theme::unorm(mou_core::theme::WARNING, 1.0);
    let mut engine = Engine::new();
    let (crossed, nodes) = figure_of_eight(&mut engine);
    engine.submit(Command::SetMode { mode: Mode::Pieces });
    settle(&mut engine);
    assert_eq!(
        engine.scene().pieces.problem(crossed),
        Some(CurveProblem::SelfContact)
    );
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    assert_eq!(
        drawn_in(&engine, warning).1,
        1,
        "the same paths: still true"
    );
    let cuts = engine.scene().pieces.cuts();
    // A node moves: no cut, and the warning of the old paths goes.
    let at = seed(&engine, -60.0, 1210.0, true);
    lines::move_node(&mut engine, nodes[0], at, 600);
    settle(&mut engine);
    assert_eq!(engine.scene().pieces.cuts(), cuts);
    assert_eq!(engine.scene().pieces.problem(crossed), None);
    assert_eq!(drawn_in(&engine, warning), (0, 0));
    let json = engine.write_update_json().expect("an update").to_owned();
    let update: mou_core::UiUpdate = serde_json::from_str(&json).expect("valid JSON");
    let curves = update.lines.expect("the lines section").curves;
    assert_eq!(curves[0].problem, None);
    // Back in the pieces mode: cut, and the warning is back.
    engine.submit(Command::SetMode { mode: Mode::Pieces });
    settle(&mut engine);
    assert_eq!(
        engine.scene().pieces.problem(crossed),
        Some(CurveProblem::SelfContact)
    );
    assert_eq!(drawn_in(&engine, warning).1, 1);
}

// ---------------------------------------------------------------------------------------------
// The mirror (M3-T15)

/// A half bodice front traced with the mirror on at `size`: one line of taut stretches from
/// the pit of the throat (on the centre) round the neck, along the shoulder, down the
/// armhole and the side and along the waist to the centre front (on the centre), and a piece
/// seeded at the bust point. No line of the user runs along the centre: the middle line closes
/// the zone.
fn half_front(size: u32) -> (Engine, PieceId) {
    let mut engine = Engine::new();
    assert!(
        engine.document().symmetry,
        "a new project has the mirror on"
    );
    if size != 44 {
        apply_size(&mut engine, size, 50);
    }
    let anchors = [
        LandmarkKey::NeckFront,
        LandmarkKey::NeckSideL,
        LandmarkKey::ShoulderL,
        LandmarkKey::UnderarmL,
        LandmarkKey::WaistSideL,
        LandmarkKey::WaistFront,
    ]
    .map(|key| lines::landmark(&engine, key));
    lines::add_curve(&mut engine, CurveKind::Geodesic, &anchors, false);
    let seed = lines::landmark(&engine, LandmarkKey::BustApexL);
    let id = engine.new_piece_id().expect("ids left");
    let edit = Edit::AddPiece {
        id,
        seed,
        name: Box::default(),
    };
    engine
        .apply_line_edit(edit, None, EditLabel::AddPiece)
        .expect("a valid piece");
    settle(&mut engine);
    (engine, id)
}

/// The zone of a half front closes on the middle line at the sizes 38, 44 and 54, also where
/// the middle line leaves the plane by hundredths of a millimetre (44 and 54, M3-T10): one
/// piece `ok`, on the centre front, cut once on the fold. With the mirror off the same line
/// closes nothing (M3-T15).
#[test]
fn the_middle_line_closes_a_half_front_at_three_sizes() {
    for size in CHECK_SIZES {
        let (mut engine, id) = half_front(size);
        let (status, area) = status(&engine, id);
        assert_eq!(status, PieceStatus::Ok, "size {size}");
        assert!(
            (20_000.0..120_000.0).contains(&area),
            "size {size}: {area} mm²"
        );
        let scene = &engine.scene().pieces;
        assert_eq!(scene.centres(id), mou_core::scene::pieces::CENTRE_FRONT_BIT);
        assert_eq!(
            engine.copies().copies(id),
            mou_core::Copies::One,
            "on the fold"
        );
        assert_eq!(engine.document().mirrored.copies(id), mou_core::Copies::One);
        // The centres are never a problem of the lines.
        assert!(
            scene.warnings().is_empty(),
            "size {size}: {:?}",
            scene.warnings()
        );
        // The cut keeps the surface.
        let total: f64 = scene.region_areas().sum();
        let body = body_area(&engine);
        assert!((total - body).abs() <= 1e-4 * body, "size {size}");
        // The centre front as a seam: cut twice, one mirrored.
        engine.submit(Command::Edit {
            edit: Edit::SetEdgeCentre {
                edge: mou_core::EdgeKey {
                    piece: id,
                    curve: CurveId::CENTRE_FRONT,
                },
                kind: Some(mou_core::CentreKind::Seam),
            },
            gesture: None,
        });
        settle(&mut engine);
        assert_eq!(engine.copies().copies(id), mou_core::Copies::MirroredPair);
        let view = engine.pieces_view().pieces.iter().find(|p| p.id == id);
        assert_eq!(view.map(|p| p.copies), Some(mou_core::Copies::MirroredPair));
        // The mirror off: the line alone does not close the zone.
        engine.submit(Command::Edit {
            edit: Edit::SetSymmetry { on: false },
            gesture: None,
        });
        settle(&mut engine);
        assert_ne!(
            engine.scene().pieces.status(id).0,
            PieceStatus::Ok,
            "size {size}"
        );
        assert_eq!(engine.scene().pieces.centres(id), 0);
        // Back on: the same piece.
        engine.submit(Command::Undo {});
        settle(&mut engine);
        assert_eq!(
            engine.scene().pieces.status(id),
            (status, area),
            "size {size}"
        );
    }
}
