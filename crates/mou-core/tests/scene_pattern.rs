//! The pattern scene (M2-T18): the reference garments flattened on the table at three sizes,
//! read from the protocol (`pattern` section and geometry buffer); a dragged line that
//! flattens again only the piece it touches; a new size; undo; a slow clock that spreads the
//! work over many frames and ends where the uncapped work ends; a removed piece; idle frames.
//!
//! Only invariants and equalities between the sides of a seam: the recipes of the reference
//! garments change (their darts), the numbers of their pieces with them.

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

// Also a module of `make_golden`, which keeps it private.
#[allow(clippy::duplicate_mod)]
#[path = "common/lines.rs"]
mod lines;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

use make_golden::{CHECK_SIZES, GOLDEN_SIZE, Garment, apply_size, golden_dir, replay};
use mou_core::{
    Command, CurveId, Document, Edit, EditLabel, Engine, FlattenIssueKind, GestureId, Mode, NodeId,
    PatternEdgeKind, PatternView, PieceId, PieceStatus, UiUpdate,
};
use mou_pattern::flatten::checks::{LOOSE_LIMIT, TIGHT_LIMIT, TIGHT_NOTE};

fn document(garment: Garment) -> Document {
    let path = golden_dir().join(garment.dir()).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Frames until no curve is stale and no piece waits for its flattening, then one more.
fn settle(engine: &mut Engine) -> u32 {
    let frames = engine.settle();
    assert!(
        frames < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
    frames
}

/// A new engine with `garment` on the body of `size`, in the pattern mode, settled.
fn garment_at(garment: Garment, size: u32) -> Engine {
    let mut engine = Engine::new();
    replay(&mut engine, &document(garment));
    if size != GOLDEN_SIZE {
        apply_size(&mut engine, size, 50);
    }
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

/// The `pattern` section as the UI receives it (a full update, through JSON) and the
/// geometry buffer of its revision.
fn table(engine: &mut Engine) -> (PatternView, Vec<f32>) {
    engine.mark_all_dirty();
    engine.process();
    let json = engine
        .write_update_json()
        .expect("a full update")
        .to_owned();
    let update: UiUpdate = serde_json::from_str(&json).expect("an update");
    let view = update.pattern.expect("the pattern section");
    (view, engine.pattern_geometry().to_vec())
}

fn point(geometry: &[f32], i: u32) -> (f64, f64) {
    let i = 2 * i as usize;
    (f64::from(geometry[i]), f64::from(geometry[i + 1]))
}

fn polyline_len(geometry: &[f32], offset: u32, count: u32) -> f64 {
    (offset..offset + count)
        .collect::<Vec<_>>()
        .windows(2)
        .map(|w| {
            let (a, b) = (point(geometry, w[0]), point(geometry, w[1]));
            (b.0 - a.0).hypot(b.1 - a.1)
        })
        .sum()
}

/// Checks what the protocol promises of every piece on the table (D40, notes of T17 and
/// T19); returns the box of each on the table.
fn check_table(view: &PatternView, geometry: &[f32], what: &str) -> Vec<[f64; 4]> {
    assert_eq!(geometry.len() % 2, 0, "{what}");
    let mut boxes = Vec::new();
    for (k, piece) in view.pieces.iter().enumerate() {
        if k > 0 {
            assert!(view.pieces[k - 1].id < piece.id, "{what}: by id");
        }
        let o = piece.outline;
        assert!(o.count >= 4, "{what}: piece {} has an outline", piece.id.0);
        assert!(
            ((o.offset + o.count) * 2) as usize <= geometry.len(),
            "{what}"
        );
        assert_eq!(
            point(geometry, o.offset),
            point(geometry, o.offset + o.count - 1),
            "{what}: closed"
        );
        let area: f64 = (o.offset..o.offset + o.count - 1)
            .map(|i| {
                let (a, b) = (point(geometry, i), point(geometry, i + 1));
                a.0 * b.1 - b.0 * a.1
            })
            .sum::<f64>()
            / 2.0;
        assert!(area < 0.0, "{what}: counter-clockwise on the table, {area}");
        // The edges cover the outline, one after the other, sharing their ends.
        let mut next = o.offset;
        for e in &piece.edges {
            assert_eq!(e.span.offset, next, "{what}: edges follow each other");
            assert!(e.span.count >= 2, "{what}");
            next = e.span.offset + e.span.count - 1;
            let len = polyline_len(geometry, e.span.offset, e.span.count);
            assert!(
                (len - e.len_mm).abs() < 1e-3 * e.len_mm.max(1.0),
                "{what}: lenMm {} is the drawn length {len}",
                e.len_mm
            );
        }
        assert_eq!(next, o.offset + o.count - 1, "{what}: edges reach the end");
        // In the frame of the piece from the origin, and on the table.
        let (mut x1, mut y1) = (f64::MIN, f64::MIN);
        for i in o.offset..o.offset + o.count {
            let (x, y) = point(geometry, i);
            assert!(x >= -1e-3 && y >= -1e-3, "{what}: origin at the top left");
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        let [ax, ay] = piece.at_mm.map(f64::from);
        assert!(ax >= -1e-3 && ay >= -1e-3, "{what}");
        assert!(
            ax + x1 <= f64::from(view.table_mm[0]) + 1e-2
                && ay + y1 <= f64::from(view.table_mm[1]) + 1e-2,
            "{what}: on the table"
        );
        boxes.push([ax, ay, ax + x1, ay + y1]);
    }
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[i + 1..] {
            let apart = a[2] < b[0] || b[2] < a[0] || a[3] < b[1] || b[3] < a[1];
            assert!(apart, "{what}: pieces overlap on the table: {a:?} {b:?}");
        }
    }
    boxes
}

/// Per piece, per curve, the lengths of its seam edges, sorted.
fn seam_lengths(view: &PatternView) -> BTreeMap<PieceId, BTreeMap<CurveId, Vec<f64>>> {
    let mut out: BTreeMap<PieceId, BTreeMap<CurveId, Vec<f64>>> = BTreeMap::new();
    for piece in &view.pieces {
        for e in piece
            .edges
            .iter()
            .filter(|e| e.kind == PatternEdgeKind::Seam)
        {
            out.entry(piece.id)
                .or_default()
                .entry(e.curve)
                .or_default()
                .push(e.len_mm);
        }
    }
    for curves in out.values_mut() {
        for lens in curves.values_mut() {
            lens.sort_by(f64::total_cmp);
        }
    }
    out
}

fn piece_view(view: &PatternView, id: PieceId) -> &mou_core::PatternPieceView {
    view.pieces
        .iter()
        .find(|p| p.id == id)
        .expect("the piece is on the table")
}

/// The points of piece `id` in the geometry buffer.
fn piece_points(view: &PatternView, geometry: &[f32], id: PieceId) -> Vec<f32> {
    let o = piece_view(view, id).outline;
    geometry[2 * o.offset as usize..2 * (o.offset + o.count) as usize].to_vec()
}

#[test]
fn reference_garments_lie_flat_on_the_table_at_three_sizes() {
    for garment in Garment::ALL {
        for size in CHECK_SIZES {
            let what = format!("{garment:?} {size}");
            let mut engine = garment_at(garment, size);
            let (view, geometry) = table(&mut engine);
            let ids = engine.document().pieces.ids().to_vec();
            assert_eq!(
                view.pieces.len(),
                ids.len(),
                "{what}: every piece on the table"
            );
            check_table(&view, &geometry, &what);
            for piece in &view.pieces {
                assert!(!piece.stale, "{what}");
                assert!(
                    !matches!(
                        piece.issue,
                        Some(
                            FlattenIssueKind::Flipped
                                | FlattenIssueKind::Overlap
                                | FlattenIssueKind::Failed
                        )
                    ),
                    "{what}: piece {} {:?}",
                    piece.id.0,
                    piece.issue
                );
                // The two numbers of the signed warning, and the key that follows from them
                // (D45, M2-F06): `tight` beyond its limit; a close fit, between the note and
                // the limit, is `snug`; else `loose` beyond its own.
                for pct in [piece.tight_pct, piece.loose_pct] {
                    assert!(pct.is_finite() && pct >= 0.0, "{what}: {pct}");
                }
                // In % and `f32`: a thousandth of a point either way of the limit is either.
                let over = |pct: f32, limit: f64| f64::from(pct) - 100.0 * limit;
                let (tight, snug, loose) = (
                    over(piece.tight_pct, TIGHT_LIMIT),
                    over(piece.tight_pct, TIGHT_NOTE),
                    over(piece.loose_pct, LOOSE_LIMIT),
                );
                match piece.issue {
                    Some(FlattenIssueKind::Tight) => assert!(tight > -1e-3, "{what}"),
                    Some(FlattenIssueKind::Snug) => {
                        assert!(snug > -1e-3 && tight < 1e-3, "{what}");
                    }
                    Some(FlattenIssueKind::Loose) => {
                        assert!(loose > -1e-3 && snug < 1e-3, "{what}");
                    }
                    None => assert!(snug < 1e-3 && loose < 1e-3, "{what}"),
                    Some(_) => {}
                }
                // No reference garment has a warning on the form (M2-F06).
                assert_ne!(piece.issue, Some(FlattenIssueKind::Tight), "{what}");
                // The darts of the recipe: every piece of the bodice, the back of the skirt
                // (its front has none, M2 review).
                let darted = garment == Garment::Bodice || piece.id == ids[1];
                assert_eq!(
                    piece.edges.iter().any(|e| e.kind == PatternEdgeKind::Dart),
                    darted,
                    "{what}: the darts of the recipe, piece {}",
                    piece.id.0
                );
                assert!(
                    piece.edges.iter().any(|e| e.kind == PatternEdgeKind::Free),
                    "{what}: hem, waist or neckline"
                );
            }
            // The two sides of every seam, as the UI reads them, within 0.1 mm.
            let seams = seam_lengths(&view);
            assert_eq!(seams.len(), 2, "{what}: front and back have seams");
            let (a, b) = (&seams[&ids[0]], &seams[&ids[1]]);
            assert_eq!(
                a.keys().collect::<Vec<_>>(),
                b.keys().collect::<Vec<_>>(),
                "{what}: the same lines are seams on both"
            );
            for (curve, lens) in a {
                let other = &b[curve];
                assert_eq!(lens.len(), other.len(), "{what}: curve {}", curve.0);
                for (x, y) in lens.iter().zip(other) {
                    assert!(
                        (x - y).abs() < 0.1,
                        "{what}: seam along curve {}: {x} and {y} mm",
                        curve.0
                    );
                }
            }
            println!(
                "{what}: table {:?} mm, tight / loose {:?} %, issues {:?}",
                view.table_mm,
                view.pieces
                    .iter()
                    .map(|p| (p.tight_pct, p.loose_pct))
                    .collect::<Vec<_>>(),
                view.pieces.iter().map(|p| p.issue).collect::<Vec<_>>()
            );
        }
    }
}

static NOW_MS: AtomicU64 = AtomicU64::new(0);

/// A clock that jumps 10 ms at every reading: every cap is over at once.
fn slow_clock() -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let ms = NOW_MS.fetch_add(10, Ordering::Relaxed) as f64;
    ms
}

/// A node of the waist on the front of the bodice, away from the centre and the darts, and
/// where it is.
fn front_waist_node(engine: &Engine) -> (NodeId, glam::Vec3A) {
    let doc = engine.document();
    let body = &engine.scene().body;
    let surface = body.surface();
    // The waist is the line through the bottom of the front and the back; the darts end on
    // it. A node of the waist on no other curve is not a dart's.
    let lines = &doc.lines;
    let shared = |n: NodeId| lines.curves().filter(|c| c.nodes.contains(&n)).count() > 1;
    lines
        .curves()
        .filter(|c| c.nodes.len() >= 4)
        .flat_map(|c| c.nodes.iter().copied())
        .filter(|&n| !shared(n))
        .map(|n| {
            let at = lines.node(n).expect("a node");
            let p = body
                .surface_point(at)
                .expect("on the body")
                .position(surface.topo, surface.pos);
            (n, p)
        })
        .filter(|(_, p)| p.z > 0.0 && (30.0..90.0).contains(&p.x))
        .min_by(|a, b| a.1.y.total_cmp(&b.1.y))
        .expect("a node low on the front")
}

fn seed_below(engine: &Engine, p: glam::Vec3A, down_mm: f32) -> mou_core::Anchor {
    let ray = mou_math::Ray::new(
        glam::Vec3A::new(p.x, p.y - down_mm, 1000.0),
        glam::Vec3A::new(0.0, 0.0, -1.0),
    );
    let hit = engine
        .scene()
        .body
        .raycast(&ray, f32::INFINITY)
        .expect("the ray hits the body");
    mou_core::scene::anchor(hit.point)
}

/// The piece whose region holds the point `p` of the front, and the other.
fn front_and_back(engine: &Engine) -> (PieceId, PieceId) {
    let ids = engine.document().pieces.ids();
    let front = ids
        .iter()
        .copied()
        .find(|&id| {
            let seed = engine.document().pieces.get(id).expect("a piece").seed;
            let body = &engine.scene().body;
            let surface = body.surface();
            body.surface_point(seed)
                .expect("on the body")
                .position(surface.topo, surface.pos)
                .z
                > 0.0
        })
        .expect("a front");
    let back = ids.iter().copied().find(|&id| id != front).expect("a back");
    (front, back)
}

#[test]
fn a_dragged_line_flattens_again_only_the_piece_it_touches() {
    let mut engine = garment_at(Garment::Bodice, GOLDEN_SIZE);
    let (front, back) = front_and_back(&engine);
    let (node, p) = front_waist_node(&engine);
    let (before, geometry) = table(&mut engine);
    let front_before = piece_points(&before, &geometry, front);
    let back_before = piece_points(&before, &geometry, back);
    let flattens = engine.scene().pattern.piece_flattens(front).0;
    let back_flattens = engine.scene().pattern.piece_flattens(back).0;

    // Down by 4 mm, then 8: without a clock, flattened again in the same frame.
    let mut last = front_before.clone();
    for (k, down) in [4.0, 8.0].into_iter().enumerate() {
        let at = seed_below(&engine, p, down);
        lines::move_node(&mut engine, node, at, 900);
        engine.process();
        assert_eq!(engine.pattern_pending(), 0);
        let (view, geometry) = table(&mut engine);
        check_table(&view, &geometry, "drag");
        assert!(view.revision != before.revision, "a new revision");
        let now = piece_points(&view, &geometry, front);
        assert_ne!(now, last, "step {k}: the front changed");
        assert!(!piece_view(&view, front).stale);
        assert_eq!(
            piece_points(&view, &geometry, back),
            back_before,
            "the back did not"
        );
        last = now;
        let scene = &engine.scene().pattern;
        assert_eq!(scene.piece_flattens(front).0, flattens + 1 + k as u64);
        assert_eq!(
            scene.piece_flattens(back).0,
            back_flattens,
            "the back is not flattened"
        );
    }

    // With a cap that is over at once: the front is stale for some frames, the back never.
    engine.set_clock(Some(slow_clock));
    let at = seed_below(&engine, p, 12.0);
    lines::move_node(&mut engine, node, at, 900);
    engine.process();
    let (view, _) = table(&mut engine);
    assert!(piece_view(&view, front).stale, "the front waits");
    assert!(!piece_view(&view, back).stale, "the back does not");
    assert!(engine.pattern_pending() > 0);
    let frames = settle(&mut engine);
    assert!(frames > 2, "spread over {frames} frames");
    let (view, _) = table(&mut engine);
    assert!(view.pieces.iter().all(|p| !p.stale), "and done");
}

#[test]
fn a_slow_clock_ends_where_the_uncapped_work_ends() {
    let mut fast = garment_at(Garment::Skirt, GOLDEN_SIZE);
    let mut slow = Engine::new();
    slow.set_clock(Some(slow_clock));
    replay(&mut slow, &document(Garment::Skirt));
    slow.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    let frames = settle(&mut slow);
    assert!(frames > 10, "the cap spreads the work: {frames} frames");
    let (mut a, ga) = table(&mut fast);
    let (b, gb) = table(&mut slow);
    a.revision = b.revision;
    assert_eq!(a, b);
    assert_eq!(ga, gb, "the same bytes");
}

#[test]
fn undo_brings_back_the_same_table_and_a_new_size_another() {
    let mut engine = garment_at(Garment::Bodice, GOLDEN_SIZE);
    let (front, _) = front_and_back(&engine);
    let (start, start_geometry) = table(&mut engine);
    let (node, p) = front_waist_node(&engine);
    let at = seed_below(&engine, p, 10.0);
    lines::move_node(&mut engine, node, at, 900);
    engine.submit(Command::EndGesture {
        gesture: GestureId(900),
    });
    settle(&mut engine);
    let (moved, moved_geometry) = table(&mut engine);
    assert_ne!(
        piece_points(&moved, &moved_geometry, front),
        piece_points(&start, &start_geometry, front)
    );
    engine.submit(Command::Undo {});
    settle(&mut engine);
    let (mut undone, undone_geometry) = table(&mut engine);
    assert_ne!(undone.revision, moved.revision);
    undone.revision = start.revision;
    assert_eq!(undone, start, "undo: the table of before");
    assert_eq!(undone_geometry, start_geometry, "bit for bit");

    // A new size, with a clock that leaves curves stale: the pieces follow the body at once
    // from the flattening they had (warm, stale), then are flattened anew.
    let area = |view: &PatternView, geometry: &[f32], id: PieceId| {
        let o = piece_view(view, id).outline;
        -(o.offset..o.offset + o.count - 1)
            .map(|i| {
                let (a, b) = (point(geometry, i), point(geometry, i + 1));
                a.0 * b.1 - b.0 * a.1
            })
            .sum::<f64>()
            / 2.0
    };
    let small = area(&start, &start_geometry, front);
    engine.set_clock(Some(slow_clock));
    engine.submit(Command::ApplySize {
        size: 54,
        gesture: GestureId(901),
    });
    engine.process();
    assert!(engine.curves_pending() > 0, "the curves are stale");
    let (warm, _) = table(&mut engine);
    assert!(
        warm.pieces.iter().all(|p| p.stale),
        "stale while the curves are"
    );
    assert!(
        engine.scene().pattern.piece_flattens(front).1 > 0,
        "a warm start"
    );
    settle(&mut engine);
    let (big, big_geometry) = table(&mut engine);
    check_table(&big, &big_geometry, "54");
    assert!(big.pieces.iter().all(|p| !p.stale));
    assert!(area(&big, &big_geometry, front) > small, "the front grows");
    // And it is the table of a new engine at that size.
    let mut fresh = garment_at(Garment::Bodice, 54);
    let (mut other, other_geometry) = table(&mut fresh);
    other.revision = big.revision;
    assert_eq!(other, big);
    assert_eq!(other_geometry, big_geometry);
}

#[test]
fn a_removed_piece_leaves_the_table_and_its_seams_are_free() {
    let mut engine = garment_at(Garment::Skirt, GOLDEN_SIZE);
    let (front, back) = front_and_back(&engine);
    let flattens = engine.scene().pattern.flattens();
    engine
        .apply_line_edit(Edit::RemovePiece { id: back }, None, EditLabel::RemovePiece)
        .expect("a piece");
    settle(&mut engine);
    let (view, geometry) = table(&mut engine);
    assert_eq!(view.pieces.len(), 1);
    assert_eq!(view.pieces[0].id, front);
    check_table(&view, &geometry, "front alone");
    assert!(
        view.pieces[0]
            .edges
            .iter()
            .all(|e| e.kind != PatternEdgeKind::Seam),
        "nothing to sew the front to"
    );
    assert_eq!(
        engine.scene().pattern.flattens(),
        flattens,
        "the front is the same piece"
    );
    // Undo: the back is back, with its seams, without flattening anything.
    engine.submit(Command::Undo {});
    settle(&mut engine);
    let (view, geometry) = table(&mut engine);
    assert_eq!(view.pieces.len(), 2);
    check_table(&view, &geometry, "both");
    assert_eq!(seam_lengths(&view).len(), 2);
    assert_eq!(engine.scene().pattern.flattens(), flattens);
}

#[test]
fn the_table_waits_for_someone_to_look_and_idle_frames_send_nothing() {
    let mut engine = Engine::new();
    replay(&mut engine, &document(Garment::Skirt));
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    assert_eq!(
        engine.scene().pattern.flattens(),
        0,
        "not in the lines mode"
    );
    for &id in engine.document().pieces.ids() {
        assert_eq!(engine.scene().pieces.status(id).0, PieceStatus::Ok);
    }
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    let flattens = engine.scene().pattern.flattens();
    assert_eq!(flattens, 2);
    let revision = engine.scene().pattern.view().revision;
    engine.write_update_json();
    for _ in 0..10 {
        engine.process();
        assert!(engine.write_update_json().is_none(), "nothing to send");
    }
    assert_eq!(engine.scene().pattern.view().revision, revision);
    // Back to the lines: a dragged line flattens nothing until the table is looked at again.
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    let (front, _) = front_and_back(&engine);
    let node = engine.document().lines.curve_at(0).nodes[1];
    let at = engine.document().lines.node(node).expect("a node");
    let p = {
        let body = &engine.scene().body;
        let s = body.surface();
        body.surface_point(at)
            .expect("on the body")
            .position(s.topo, s.pos)
    };
    let at = seed_below(&engine, p, 5.0);
    lines::move_node(&mut engine, node, at, 77);
    settle(&mut engine);
    assert_eq!(engine.scene().pattern.flattens(), flattens);
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    assert!(engine.scene().pattern.flattens() > flattens);
    let _ = front;
}

/// The counter of the work left says what the next frames will do (M2 review m6): a size
/// changed in the pattern mode with a slow clock leaves pieces to flatten; out of the pattern
/// mode nothing runs, so nothing is pending, and the wait for "everything done" ends; back on
/// the table the work resumes and ends.
#[test]
fn nothing_is_pending_while_nobody_looks_at_the_table() {
    let mut engine = garment_at(Garment::Skirt, GOLDEN_SIZE);
    engine.set_clock(Some(slow_clock));
    engine.submit(Command::ApplySize {
        size: 38,
        gesture: GestureId(70),
    });
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
    assert!(engine.pattern_pending() > 0, "the slow clock leaves work");
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.process();
    assert_eq!(engine.pattern_pending(), 0, "nobody looks at the table");
    settle(&mut engine);
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    let frames = settle(&mut engine);
    assert!(frames > 1, "the work resumes: {frames} frames");
    let (view, _) = table(&mut engine);
    assert!(view.pieces.iter().all(|p| !p.stale), "and ends");
}

/// `p` on the canvas of `engine`, CSS px.
fn px_of(engine: &Engine, p: glam::Vec3A) -> glam::Vec2 {
    let camera = engine.camera();
    let viewport = engine.viewport();
    let view_proj = camera.proj(viewport.aspect()) * camera.view();
    mou_math::project_to_px(view_proj, p.into(), viewport.size_css())
        .expect("in front of the camera")
        .0
}

fn pointer(engine: &mut Engine, phase: mou_core::PointerPhase, at: glam::Vec2, gesture: u32) {
    engine.submit(Command::Pointer {
        phase,
        x_px: at.x,
        y_px: at.y,
        role: mou_core::PointerRole::Tool,
        device: mou_core::PointerDevice::Mouse,
        gesture: GestureId(gesture),
    });
    engine.process();
}

#[test]
fn beside_the_table_a_dragged_node_changes_the_piece_at_every_frame() {
    use mou_core::PointerPhase::{Down, Move, Up};
    let mut engine = garment_at(Garment::Bodice, GOLDEN_SIZE);
    let (front, back) = front_and_back(&engine);
    let (node, p) = front_waist_node(&engine);
    let anchor = engine.document().lines.node(node).expect("a node");
    let curves = engine.document().lines.curve_ids().len();
    let steps = engine.history().undo_len();
    let (start, geometry) = table(&mut engine);
    let mut last = piece_points(&start, &geometry, front);
    let back_points = piece_points(&start, &geometry, back);

    let from = px_of(&engine, p);
    pointer(&mut engine, Down, from, 7);
    for k in 1..=4_u8 {
        pointer(
            &mut engine,
            Move,
            from + glam::Vec2::new(0.0, 4.0 * f32::from(k)),
            7,
        );
        let (view, geometry) = table(&mut engine);
        let now = piece_points(&view, &geometry, front);
        assert_ne!(now, last, "frame {k}: the front follows the node");
        assert!(
            !piece_view(&view, front).stale,
            "no clock: done in the frame"
        );
        assert_eq!(piece_points(&view, &geometry, back), back_points);
        last = now;
    }
    pointer(&mut engine, Up, from + glam::Vec2::new(0.0, 16.0), 7);
    assert_ne!(engine.document().lines.node(node), Some(anchor), "moved");
    assert_eq!(engine.document().lines.curve_ids().len(), curves);
    assert_eq!(engine.history().undo_len(), steps + 1, "one undo step");

    // A drag from the body, inside the front, orbits: no line is drawn here.
    let seed = engine.document().pieces.get(front).expect("the front").seed;
    let inside = {
        let body = &engine.scene().body;
        let s = body.surface();
        body.surface_point(seed)
            .expect("on the body")
            .position(s.topo, s.pos)
    };
    let at = px_of(&engine, inside);
    engine.take_view_changed();
    pointer(&mut engine, Down, at, 8);
    pointer(&mut engine, Move, at + glam::Vec2::new(60.0, 0.0), 8);
    pointer(&mut engine, Up, at + glam::Vec2::new(60.0, 0.0), 8);
    assert!(engine.take_view_changed(), "the camera turned");
    assert_eq!(engine.document().lines.curve_ids().len(), curves);
    assert_eq!(engine.history().undo_len(), steps + 1);
}

/// A new engine with the grid of [`lines::torso_grid`] and a piece in each of its first
/// `count` regions, in the pattern mode, settled.
fn grid_garment(count: usize) -> Engine {
    let mut engine = Engine::new();
    let seeds = lines::torso_grid(&mut engine);
    engine.process();
    for seed in seeds.into_iter().take(count) {
        let id = engine.new_piece_id().expect("ids left");
        engine
            .apply_line_edit(
                Edit::AddPiece {
                    id,
                    seed,
                    name: Box::default(),
                },
                None,
                EditLabel::AddPiece,
            )
            .expect("a piece");
    }
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

#[test]
fn twenty_four_pieces_of_a_grid_lie_on_the_table() {
    let started = std::time::Instant::now();
    let mut engine = grid_garment(24);
    println!("grid: {:?}", started.elapsed());
    let statuses: Vec<_> = engine
        .document()
        .pieces
        .ids()
        .iter()
        .map(|&id| engine.scene().pieces.status(id).0)
        .collect();
    assert!(
        statuses.iter().all(|&s| s == PieceStatus::Ok),
        "{statuses:?}"
    );
    let faces: Vec<u32> = engine
        .document()
        .pieces
        .ids()
        .iter()
        .map(|&id| {
            engine
                .scene()
                .pattern
                .mesh(id)
                .map_or(0, |m| m.topo.face_count())
        })
        .collect();
    println!("grid: triangles per piece {faces:?}");
    let (view, geometry) = table(&mut engine);
    assert_eq!(view.pieces.len(), 24);
    check_table(&view, &geometry, "grid");
    // Every piece is sewn to its neighbours: four seams, more where a vertical meets a girth.
    let seams = seam_lengths(&view);
    assert_eq!(seams.len(), 24, "every piece has seams");
    println!(
        "grid: table {:?} mm, issues {:?}",
        view.table_mm,
        view.pieces.iter().map(|p| p.issue).collect::<Vec<_>>()
    );
}

#[test]
fn the_pieces_on_the_body_take_the_tint_of_their_strain() {
    let mut engine = garment_at(Garment::Bodice, GOLDEN_SIZE);
    let ids = engine.document().pieces.ids().to_vec();
    let plain: Vec<[u8; 4]> = ids
        .iter()
        .map(|id| mou_core::theme::unorm(id.color_linear(), mou_core::theme::PIECE_ALPHA))
        .collect();
    let tinted = |engine: &Engine| {
        let draw = engine.scene().pieces.draw();
        draw.colors.iter().filter(|c| !plain.contains(c)).count()
    };
    let total = engine.scene().pieces.draw().colors.len();
    let some = tinted(&engine);
    // The reference bodice pulls and spares by some percent here and there (it is `tight`).
    assert!(
        some > 0 && some < total,
        "{some} of {total} vertices tinted"
    );
    // Tinted by more or less fabric, at the alpha of the piece.
    let draw = engine.scene().pieces.draw();
    let alpha = plain[0][3];
    assert!(draw.colors.iter().all(|c| c[3] == alpha));
    // Elsewhere the plain colours come back.
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    let faint: Vec<[u8; 4]> = ids
        .iter()
        .map(|id| mou_core::theme::unorm(id.color_linear(), mou_core::theme::PIECE_ALPHA_FAINT))
        .collect();
    let draw = engine.scene().pieces.draw();
    assert!(draw.colors.iter().all(|c| faint.contains(c)));
    // And back in the pattern mode, the tint, without flattening anything again.
    let flattens = engine.scene().pattern.flattens();
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    assert_eq!(tinted(&engine), some);
    assert_eq!(engine.scene().pattern.flattens(), flattens);
}

/// The key of the front of the bodice follows its `tightPct`: nothing under 4 %, `snug` from
/// 4 to 12 %, `tight` from 12 % (D45, M2-F06). The bodice as drawn is `snug` at three sizes;
/// with no dart at all it is `tight`.
#[test]
fn the_key_of_a_piece_follows_its_tight_pct() {
    let front_key = |without: &[usize], size: u32| {
        let mut engine = Engine::new();
        let doc = document(Garment::Bodice);
        replay(&mut engine, &doc);
        for &line in without {
            let id = doc.lines.curve_at(line).id;
            engine
                .apply_line_edit(Edit::RemoveCurve { id }, None, EditLabel::DeleteLine)
                .expect("a dart");
        }
        if size != GOLDEN_SIZE {
            apply_size(&mut engine, size, 50);
        }
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        settle(&mut engine);
        let front = engine.document().pieces.ids()[0];
        let (view, _) = table(&mut engine);
        let piece = piece_view(&view, front).clone();
        let expected = match piece.tight_pct {
            p if f64::from(p) < 100.0 * TIGHT_NOTE - 1e-3 => None,
            p if f64::from(p) < 100.0 * TIGHT_LIMIT - 1e-3 => Some(FlattenIssueKind::Snug),
            _ => Some(FlattenIssueKind::Tight),
        };
        if piece.issue != Some(FlattenIssueKind::Loose) {
            assert_eq!(piece.issue, expected, "size {size}: {} %", piece.tight_pct);
        }
        piece
    };
    for size in CHECK_SIZES {
        let snug = front_key(&[], size);
        assert_eq!(snug.issue, Some(FlattenIssueKind::Snug), "size {size}");
        let tight = front_key(&[7, 8], size);
        assert_eq!(tight.issue, Some(FlattenIssueKind::Tight), "size {size}");
    }
}
