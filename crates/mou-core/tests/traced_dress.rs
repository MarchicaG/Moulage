//! Lines traced one after the other meet at every size, whatever the order.
//!
//! The side of the body ends under the arm, on the reference of the armhole; the traced
//! armhole leaves that reference by up to 2.8 mm between its nodes, more or less from a size to
//! the next. A garment traced at 44 had a side that reached the armhole at 40, 42 and 44 and
//! stopped short of it at 38 and from 46 on: there the front and the back were one piece, and
//! the print of 44 with 46 was refused because their pieces were not the same.

use glam::{Vec2, Vec3A};
use mou_core::scene::entry::Verdict;
use mou_core::{
    Anchor, Command, CurveKind, Edit, EditLabel, Engine, Event, GestureId, LandmarkKey, Mode,
    Paper, PieceId, PieceStatus, PointerDevice, PointerPhase, PointerRole, RefLineKey,
    RefLineKey::{ArmholeL, Hips, NeckBase, ShoulderLineL, SideL, Waist},
    SizesRefusal,
};
use mou_mesh::SurfacePoint;

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

/// The front and the back above the waist, then below it.
const SEEDS: [Anchor; 4] = [
    seed(20860, 0.041_863_665, 0.357_560_96),
    seed(20663, 0.291_572_7, 0.373_019_16),
    seed(21069, 0.594_033_2, 0.357_197_64),
    seed(21474, 0.059_130_672, 0.477_640_7),
];

/// The tips of the darts of the front and of the back, and which node of the waist they open on.
const DARTS: [(Anchor, usize); 2] = [
    (seed(16126, 0.0, 0.0), 1),
    (seed(20616, 0.070_333_83, 0.659_475_3), 5),
];

const fn seed(face: u32, u: f32, v: f32) -> Anchor {
    Anchor { face, u, v }
}

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn apply_size(engine: &mut Engine, size: u32, gesture: u32) {
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(gesture),
    });
    settle(engine);
}

fn events(engine: &mut Engine) -> Vec<Event> {
    let Some(json) = engine.write_update_json() else {
        return Vec::new();
    };
    let update: serde_json::Value = serde_json::from_str(json).expect("json");
    let events = update["events"].as_array().cloned().unwrap_or_default();
    let event = |e| serde_json::from_value(e).expect("an event");
    events.into_iter().map(event).collect()
}

/// The lines of a dress traced in `order` at `size`, on a body in the mirror, and its pieces.
fn dress(order: &[RefLineKey], size: u32) -> Engine {
    roomy_dress(order, size, 0.0)
}

/// The same on a body with `mm` of ease.
fn roomy_dress(order: &[RefLineKey], size: u32, mm: f32) -> Engine {
    let mut engine = Engine::new();
    apply_size(&mut engine, size, 1);
    let (edit, gesture) = (Edit::SetEase { mm }, None);
    engine.submit(Command::Edit { edit, gesture });
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    let _ = events(&mut engine);
    for &line in order {
        let steps = engine.history().undo_steps();
        engine.submit(Command::TraceReference { line });
        settle(&mut engine);
        assert_eq!(events(&mut engine), [], "{line:?} of {order:?}");
        assert_eq!(engine.history().undo_steps(), steps + 1, "one step");
    }
    for (id, at) in (0..).map(PieceId).zip(SEEDS) {
        let name = Box::default();
        let edit = Edit::AddPiece { id, seed: at, name };
        let label = EditLabel::AddPiece;
        engine.apply_line_edit(edit, None, label).expect("a piece");
    }
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    let _ = events(&mut engine);
    engine
}

/// The darts from the waist of a dress traced in `order`: without them the front pulls and is not printed.
fn darts(engine: &mut Engine, order: &[RefLineKey]) {
    let label = EditLabel::DrawLine;
    let waist = order.iter().position(|&o| o == Waist).expect("traced");
    for (tip, k) in DARTS {
        let waist = engine.document().lines.curve_at(waist).nodes[k];
        let (node, id) = (engine.new_node_id(), engine.new_curve_id());
        let (node, id) = node.zip(id).expect("ids left");
        let line = Edit::AddCurve {
            id,
            kind: CurveKind::Geodesic,
            nodes: vec![node, waist],
        };
        for edit in [Edit::AddNode { id: node, at: tip }, line] {
            engine.apply_line_edit(edit, None, label).expect("a dart");
        }
    }
    settle(engine);
}

/// Whether `sizes` print together, and what is said.
fn prints(engine: &mut Engine, sizes: &[u32]) -> (bool, Vec<Event>) {
    let _ = events(engine);
    engine.submit(Command::ExportPdf {
        paper: Paper::A0,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let events = events(engine);
    let bytes = engine.take_export();
    (bytes.starts_with(b"%PDF-"), events)
}

/// The sizes that print alone.
fn printed_alone(engine: &mut Engine) -> Vec<u32> {
    let alone = SIZES.into_iter();
    alone.filter(|&size| prints(engine, &[size]).0).collect()
}

/// The curves and the kinds of the edges of every piece, in order, and the seams.
fn structure(engine: &Engine) -> String {
    let view = engine.scene().pattern.view();
    let edges = view.pieces.iter().map(|p| {
        let edges = p.edges.iter().map(|e| (e.curve, e.kind));
        (p.id, edges.collect::<Vec<_>>())
    });
    let seams = view.seams.iter().map(|s| {
        let sides = s.sides.iter().map(|s| (s.piece, s.edge));
        (s.label, s.kind, sides.collect::<Vec<_>>())
    });
    format!("{:?} {:?}", edges.collect::<Vec<_>>(), {
        seams.collect::<Vec<_>>()
    })
}

const ORDERS: [[RefLineKey; 6]; 5] = [
    // That of the walk that found it.
    [NeckBase, ShoulderLineL, ArmholeL, Hips, SideL, Waist],
    [SideL, Waist, Hips, ArmholeL, ShoulderLineL, NeckBase],
    [ShoulderLineL, SideL, NeckBase, ArmholeL, Waist, Hips],
    [ArmholeL, SideL, Waist, NeckBase, Hips, ShoulderLineL],
    [NeckBase, ArmholeL, ShoulderLineL, Waist, Hips, SideL],
];

#[test]
fn the_front_and_the_back_of_a_traced_dress_are_two_pieces_at_every_size() {
    for (k, order) in ORDERS.iter().enumerate() {
        // Traced at each end of the table and in the middle.
        let traced = [44, 38, 54, 42, 48][k];
        let mut engine = dress(order, traced);
        let made = structure(&engine);
        for (g, size) in (10..).zip(SIZES) {
            apply_size(&mut engine, size, g);
            let what = format!("traced at {traced} in the order {order:?}, at {size}");
            for id in (0..4).map(PieceId) {
                let (status, _) = engine.scene().pieces.status(id);
                assert_eq!(status, PieceStatus::Ok {}, "{what}: {id:?}");
            }
            assert_eq!(structure(&engine), made, "{what}");
        }
    }
}

/// The three ends that meet a line there share a node with it: the shoulder with the neck and
/// with the armhole, the side with the armhole. A line that only crosses has none.
#[test]
fn a_traced_line_shares_a_node_with_each_line_it_ends_on() {
    for order in &ORDERS {
        let engine = dress(order, 44);
        let lines = &engine.document().lines;
        let of = |key| {
            let k = order.iter().position(|&o| o == key).expect("traced");
            lines.curve_at(k).nodes
        };
        let shared = |a: RefLineKey, b: RefLineKey| {
            let mut nodes: Vec<_> = of(a).iter().filter(|n| of(b).contains(n)).collect();
            nodes.sort();
            nodes.dedup();
            nodes.len()
        };
        for (a, b, count) in [
            (ShoulderLineL, NeckBase, 1),
            (ShoulderLineL, ArmholeL, 1),
            (SideL, ArmholeL, 1),
            (SideL, Waist, 0),
            (SideL, Hips, 0),
        ] {
            assert_eq!(shared(a, b), count, "{a:?} and {b:?} of {order:?}");
        }
    }
}

/// The collar of a neckline out of place says "Trace the base of the neck": traced, it is in place.
#[test]
fn the_traced_base_of_the_neck_takes_a_collar() {
    for mm in [0.0, 5.0, 10.0, 15.0, 20.0] {
        for size in SIZES {
            for order in &ORDERS[..2] {
                let mut engine = roomy_dress(order, size, mm);
                let neck = order.iter().position(|&o| o == NeckBase);
                let curve = engine.document().lines.curve_at(neck.expect("traced")).id;
                let (on, gesture) = (true, GestureId(77));
                engine.submit(Command::SetCollar { curve, on, gesture });
                settle(&mut engine);
                let collars = &engine.scene().pattern.view().collars;
                let problems: Vec<_> = collars.iter().map(|c| c.problem).collect();
                assert_eq!(problems, [None], "{size} with {mm} mm of ease");
            }
        }
    }
}

/// A traced dress with its hem let down and flared, and the collar of one tap: what the chip says is what
/// happens, the wearer gets in and the collar holds at every size, those that print alone print together,
/// and one undo gives the dress back.
#[test]
fn a_collar_on_a_traced_dress_with_a_hem_holds_at_every_size() {
    for order in &ORDERS {
        let mut engine = roomy_dress(order, 44, 10.0);
        let of = |engine: &Engine, key| {
            let k = order.iter().position(|&o| o == key).expect("traced");
            engine.document().lines.curve_at(k).id
        };
        let hem = of(&engine, Hips);
        let (mm, deg) = (300.0, Some(3.0));
        for edit in [
            Edit::SetCurveDrop { curve: hem, mm },
            Edit::SetHemFan { curve: hem, deg },
        ] {
            let gesture = None;
            engine.submit(Command::Edit { edit, gesture });
        }
        darts(&mut engine, order);
        let alone = printed_alone(&mut engine);
        let curve = of(&engine, NeckBase);
        engine.submit(Command::SelectCurve { id: curve });
        settle(&mut engine);
        let worn = |engine: &Engine| {
            let entry = engine.scene().pattern.view().entry.as_ref();
            entry.expect("a garment").verdict != Verdict::No
        };
        // All on the fold, its neckline is too small for the head: the buttons of the collar open it.
        assert!(!worn(&engine), "{order:?}");
        let chip = engine.interaction().collar.expect("a neckline");
        assert_eq!((chip.problem, chip.adds_buttons), (None, true), "{order:?}");
        let (before, steps) = (engine.document().clone(), engine.history().undo_steps());
        let (on, gesture) = (true, GestureId(77));
        engine.submit(Command::SetCollar { curve, on, gesture });
        engine.submit(Command::EndGesture { gesture });
        settle(&mut engine);
        assert_eq!(engine.history().undo_steps(), steps + 1);
        for (g, size) in (200..).zip(SIZES) {
            apply_size(&mut engine, size, g);
            let collars = &engine.scene().pattern.view().collars;
            let problems: Vec<_> = collars.iter().map(|c| c.problem).collect();
            assert_eq!(problems, [None], "{size}, {order:?}");
            assert!(worn(&engine), "{size}, {order:?}");
        }
        // No size is lost for the collar.
        let now = printed_alone(&mut engine);
        assert!(alone.iter().all(|s| now.contains(s)), "{alone:?}, {now:?}");
        assert!(now.len() > 4, "{now:?}");
        let (ok, why) = prints(&mut engine, &now);
        assert!(ok, "{order:?}, {now:?}: {why:?}");
        while engine.history().undo_steps() > steps {
            engine.submit(Command::Undo {});
            settle(&mut engine);
        }
        assert_eq!(engine.document(), &before);
    }
}

/// Every size that prints prints with every other: 44 with 46 and with 48 were refused.
#[test]
fn the_sizes_of_a_traced_dress_print_together() {
    let mut engine = dress(&ORDERS[0], 44);
    darts(&mut engine, &ORDERS[0]);
    // Sizes a print of the size alone refuses are not of this test.
    let mut printed = 0;
    let alone = printed_alone(&mut engine);
    eprintln!("sizes that print alone: {alone:?}");
    for (k, &a) in alone.iter().enumerate() {
        for &b in &alone[k + 1..] {
            let (ok, why) = prints(&mut engine, &[a, b]);
            assert!(ok, "{a} with {b}: {why:?}");
            printed += 1;
        }
    }
    let (ok, why) = prints(&mut engine, &alone);
    assert!(ok, "{alone:?}: {why:?}");
    assert!(printed >= 15, "{alone:?}");
    assert!([44, 46, 48].iter().all(|s| alone.contains(s)), "{alone:?}");
}

/// A dress traced and saved before its lines were tied: the print of sizes that are not cut into
/// the same pieces says with which size, and which sizes go.
#[test]
fn a_dress_whose_lines_are_not_tied_says_which_sizes_go() {
    let mut engine = Engine::new();
    let json = include_str!("data/untied_dress.json").to_owned();
    engine.submit(Command::LoadDocument { json });
    apply_size(&mut engine, 44, 1);
    let mut print = |sizes: &[u32]| {
        let _ = events(&mut engine);
        engine.submit(Command::ExportPdf {
            paper: Paper::A4,
            title: None,
            sizes: Box::new(sizes.to_vec()),
        });
        engine.process();
        events(&mut engine).into_iter().find_map(|e| match e {
            Event::CommandRejected { sizes, .. } => sizes,
            _ => None,
        })
    };
    for (sizes, size, with, goes) in [
        (vec![44, 46], 44, 46, vec![40, 42]),
        (vec![42, 44, 46], 42, 46, vec![40, 44]),
        // 50 and 52 do not print alone.
        (vec![38, 44], 38, 44, vec![46, 48, 54]),
    ] {
        let piece = None;
        let expected = SizesRefusal::Structure {
            size,
            with,
            piece,
            goes: goes.clone(),
        };
        assert_eq!(print(&sizes), Some(expected), "{sizes:?}");
        for other in SIZES.into_iter().filter(|&s| s != size) {
            let prints = print(&[size, other]).is_none();
            assert_eq!(prints, goes.contains(&other), "{size} with {other}");
        }
    }
}

/// The curve and the length of every line, and where its nodes are.
fn drawn(engine: &Engine) -> Vec<(mou_core::CurveId, Vec<Option<Anchor>>)> {
    let lines = &engine.document().lines;
    let nodes = |c: mou_core::CurveRef| c.nodes.iter().map(|&n| lines.node(n)).collect();
    lines.curves().map(|c| (c.id, nodes(c))).collect()
}

/// The dart of the walk, begun with a finger on a phone some 14 px beside the side line and
/// drawn down to the waist: it pulled the side away, and the front and the back became one
/// piece without a word. Drawn again from every point around the bust, under the arm and down
/// the side: no line moves, no two pieces become one, a line is added or nothing is.
#[test]
fn a_dart_begun_beside_the_side_never_joins_the_front_and_the_back() {
    let mut engine = dress(&ORDERS[0], 42);
    engine.set_viewport(390.0, 844.0, 1.0);
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    let px = |engine: &Engine, key: LandmarkKey| {
        let p: Vec3A = engine.scene().body.landmark(key);
        let (camera, viewport) = (engine.camera(), engine.viewport());
        let view_proj = camera.proj(viewport.aspect()) * camera.view();
        let seen = mou_math::project_to_px(view_proj, p.into(), viewport.size_css());
        seen.expect("in front of the camera").0
    };
    let apex = px(&engine, LandmarkKey::BustApexL);
    let waist = px(&engine, LandmarkKey::WaistFront);
    let arm = px(&engine, LandmarkKey::UnderarmL);
    let to = Vec2::new(apex.x - 5.0, waist.y + 1.0);
    let mut starts = vec![apex + Vec2::new(-3.0, 3.0)];
    for k in 0..7_u8 {
        let y = arm.y + (waist.y - arm.y) * f32::from(k) / 8.0;
        for dx in [-24.0, -16.0, -8.0, 0.0] {
            starts.push(Vec2::new(arm.x + dx, y));
        }
    }
    let before = drawn(&engine);
    let mut added = 0;
    for (gesture, from) in (100..).zip(starts) {
        let mut touch = |phase, at: Vec2| {
            engine.submit(Command::Pointer {
                phase,
                x_px: at.x,
                y_px: at.y,
                role: PointerRole::Tool,
                device: PointerDevice::Touch,
                gesture: GestureId(gesture),
            });
            engine.process();
        };
        touch(PointerPhase::Down, from);
        for k in 1..=8_u8 {
            touch(PointerPhase::Move, from.lerp(to, f32::from(k) / 8.0));
        }
        touch(PointerPhase::Up, to);
        settle(&mut engine);
        let after = drawn(&engine);
        for (id, nodes) in &before {
            let now = after.iter().find(|(i, _)| i == id).expect("the line");
            let mut now = now.1.iter();
            let kept = nodes.iter().all(|n| now.any(|m| m == n));
            assert!(kept, "{id:?} moved by a line from {from}");
        }
        for id in (0..4).map(PieceId) {
            let (status, _) = engine.scene().pieces.status(id);
            assert_eq!(status, PieceStatus::Ok {}, "{id:?}, a line from {from}");
        }
        if after.len() > before.len() {
            added += 1;
            engine.submit(Command::Undo {});
            settle(&mut engine);
        }
        assert_eq!(drawn(&engine), before, "one undo, from {from}");
    }
    assert!(added >= 25, "{added} lines");
}

/// "Draw a dart from the tightest point": the point is marked on the body, also in Lines, where the
/// dart is drawn, and follows the lines.
#[test]
fn where_a_piece_pulls_too_much_is_marked_where_darts_are_drawn() {
    let mut engine = dress(&ORDERS[0], 44);
    let tight = |engine: &Engine| {
        let of = engine.pieces_view().pieces.iter().map(|p| p.id);
        let pattern = &engine.scene().pattern;
        let pulls = |id: &PieceId| {
            let issue = pattern.flat(*id).and_then(|flat| flat.issue);
            matches!(
                issue,
                Some(mou_pattern::flatten::FlattenIssue::Tight { .. })
            )
        };
        of.filter(pulls).count()
    };
    let marks = |engine: &Engine| {
        let scene = engine.scene();
        let (points, _) = scene.pattern.tight_points();
        let surface = scene.body.surface();
        let at = |p: &SurfacePoint| p.position(surface.topo, surface.pos).to_array();
        let drawn = |p: &&SurfacePoint| {
            scene
                .draw
                .segs
                .iter()
                .any(|s| s.a.map(f32::to_bits) == at(p).map(f32::to_bits))
        };
        assert_eq!(points.iter().filter(drawn).count(), points.len(), "drawn");
        points.len()
    };
    let there = tight(&engine);
    assert!(there > 0, "a front without a dart pulls");
    assert_eq!(marks(&engine), there);
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    assert_eq!(marks(&engine), there);
    engine.submit(Command::TraceReference {
        line: RefLineKey::Underbust,
    });
    settle(&mut engine);
    assert_eq!(marks(&engine), tight(&engine));
    assert_ne!(tight(&engine), 0);
}

/// With the whole body on a phone the armhole is a few px from the mark: a finger that starts on the
/// mark starts there, and the front gets a dart, not a side cut off.
#[test]
fn a_dart_begun_on_the_mark_starts_from_the_mark() {
    let mut engine = roomy_dress(&ORDERS[0], 44, 10.0);
    engine.set_viewport(390.0, 844.0, 1.0);
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    let px = |engine: &Engine, p: Vec3A| {
        let (camera, viewport) = (engine.camera(), engine.viewport());
        let view_proj = camera.proj(viewport.aspect()) * camera.view();
        let seen = mou_math::project_to_px(view_proj, p.into(), viewport.size_css());
        seen.expect("in front of the camera").0
    };
    let pieces = engine.pieces_view().pieces.len();
    for (gesture, off) in (500..).zip([[0.0, 0.0], [4.0, 0.0], [-3.0, 4.0], [0.0, -5.0]]) {
        let body = &engine.scene().body;
        let surface = body.surface();
        let (marks, _) = engine.scene().pattern.tight_points();
        let bust = body.landmark(LandmarkKey::BustApexL);
        let near = |p: &&SurfacePoint| p.position(surface.topo, surface.pos).distance(bust) < 80.0;
        let mark = *marks
            .iter()
            .find(near)
            .expect("the front pulls at the bust");
        let from = px(&engine, mark.position(surface.topo, surface.pos));
        let waist = px(&engine, body.landmark(LandmarkKey::WaistFront));
        let to = Vec2::new(from.x - 5.0, waist.y);
        let mut touch = |phase, at: Vec2| {
            engine.submit(Command::Pointer {
                phase,
                x_px: at.x,
                y_px: at.y,
                role: PointerRole::Tool,
                device: PointerDevice::Touch,
                gesture: GestureId(gesture),
            });
            engine.process();
        };
        touch(PointerPhase::Down, from + Vec2::from(off));
        for k in 1..=8_u8 {
            touch(PointerPhase::Move, from.lerp(to, f32::from(k) / 8.0));
        }
        touch(PointerPhase::Up, to);
        settle(&mut engine);
        let lines = &engine.document().lines;
        let last = lines.curves().last().expect("the dart");
        let start = lines.node(last.nodes[0]).expect("its first node");
        let start = engine
            .scene()
            .body
            .surface_point(start)
            .expect("on the body");
        assert_eq!(start.face, mark.face, "{off:?}");
        assert_eq!(engine.pieces_view().pieces.len(), pieces, "a dart, {off:?}");
        engine.submit(Command::Undo {});
        settle(&mut engine);
    }
}
