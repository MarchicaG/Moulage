//! The finish of the pattern on the table (M2-T25): the reference garments with their hem
//! lengthened and their margins, read from the protocol (`pattern` section and geometry
//! buffer) at three sizes; what is computed again when a margin or a drop changes; the
//! margin and the hem dragged on the table; a drop that does not fit; undo and a new size
//! against a new engine.
//!
//! Only invariants and the numbers the structure of the garments fixes (letters, notches in
//! pairs, a hem that grows the same on both sides of the side seam).

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

// Also a module of `make_golden`, which keeps it private.
#[allow(clippy::duplicate_mod)]
#[path = "common/lines.rs"]
mod lines;

use glam::DVec2;
use make_golden::{CHECK_SIZES, GOLDEN_SIZE, Garment, apply_size, golden_dir, replay};
use mou_core::{
    Command, CurveId, Document, EdgeKey, Edit, Engine, GestureId, Mode, PatternEdgeKind,
    PatternRefusal, PatternTarget, PatternView, PieceId, PointerPhase, SeamKind, SpreadAsk,
    UiUpdate,
};
use mou_pattern::seams::{NO_NOTCH, NotchKind};

/// Margin of the hem of the skirt, mm (as `tests/allowance_golden.rs`).
const HEM_MM: f64 = 30.0;
/// The drop of the skirt, mm: from the crotch to the knee.
const DROP_MM: f64 = 400.0;

fn document(garment: Garment) -> Document {
    let path = golden_dir().join(garment.dir()).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Frames until no curve is stale and no piece waits for its flattening, then one more.
fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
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

/// The golden trousers at `size`, on the table.
fn trousers_at(size: u32) -> Engine {
    let mut engine = Engine::new();
    let json = include_str!("../../../tests/golden/pantaloni/project.json").to_owned();
    engine.submit(Command::LoadDocument { json });
    apply_size(&mut engine, size, 50);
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

/// One edit in a gesture of its own, applied.
fn edit(engine: &mut Engine, edit: Edit, gesture: u32) {
    let gesture = GestureId(gesture);
    engine.submit(Command::Edit {
        edit,
        gesture: Some(gesture),
    });
    engine.submit(Command::EndGesture { gesture });
    settle(engine);
}

fn point(geometry: &[f32], i: u32) -> DVec2 {
    let i = 2 * i as usize;
    DVec2::new(f64::from(geometry[i]), f64::from(geometry[i + 1]))
}

fn points(geometry: &[f32], span: mou_core::Span) -> Vec<DVec2> {
    (span.offset..span.offset + span.count)
        .map(|i| point(geometry, i))
        .collect()
}

fn piece_view(view: &PatternView, id: PieceId) -> &mou_core::PatternPieceView {
    view.pieces
        .iter()
        .find(|p| p.id == id)
        .expect("the piece is on the table")
}

/// Distance from `p` to the closed polyline `ring`.
fn distance_to(ring: &[DVec2], p: DVec2) -> f64 {
    ring.windows(2)
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let ab = b - a;
            let t = if ab.length_squared() > 0.0 {
                ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
            } else {
                0.0
            };
            p.distance(a + t * ab)
        })
        .fold(f64::INFINITY, f64::min)
}

/// Whether `p` is inside the closed polyline `ring` (even-odd).
fn inside(ring: &[DVec2], p: DVec2) -> bool {
    let mut odd = false;
    for w in ring.windows(2) {
        let (a, b) = (w[0], w[1]);
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
            if p.x < x {
                odd = !odd;
            }
        }
    }
    odd
}

fn signed_area(ring: &[DVec2]) -> f64 {
    ring.windows(2).map(|w| w[0].perp_dot(w[1])).sum::<f64>() / 2.0
}

/// The margins of the skirt as it is sewn: 30 mm on the hem, none on the centre (the free
/// stretch that runs up and down: cut on the fold), 10 on the rest. Edits of the document.
fn sew_skirt(engine: &mut Engine) {
    let (view, geometry) = table(engine);
    let mut gesture = 7000;
    for piece in &view.pieces {
        for e in &piece.edges {
            let mm = if e.hem {
                HEM_MM
            } else if e.kind == PatternEdgeKind::Free {
                let p = points(&geometry, e.span);
                let chord = p[p.len() - 1] - p[0];
                if chord.y.abs() > chord.x.abs() {
                    0.0
                } else {
                    continue;
                }
            } else {
                continue;
            };
            gesture += 1;
            let edge = EdgeKey {
                piece: piece.id,
                curve: e.curve,
            };
            edit(
                engine,
                Edit::SetEdgeAllowance { edge, mm: Some(mm) },
                gesture,
            );
        }
    }
}

/// The line of the hem of the skirt: the same on both pieces.
fn hem_curve(view: &PatternView) -> CurveId {
    let mut curves = view
        .pieces
        .iter()
        .flat_map(|p| p.edges.iter().filter(|e| e.hem).map(|e| e.curve));
    let curve = curves.next().expect("a hem");
    assert!(curves.all(|c| c == curve), "one hem line");
    curve
}

/// Per seam (by letter), the printed length of its two sides.
fn seam_lengths(view: &PatternView) -> Vec<[f64; 2]> {
    view.seams
        .iter()
        .map(|s| {
            s.sides.map(|side| {
                let piece = piece_view(view, side.piece);
                piece.edges[side.edge as usize].len_mm
            })
        })
        .collect()
}

/// What the protocol promises of the finished table: the cut line closed, around the
/// outline, in the frame of the piece and on the table; the cut lines apart; notches in
/// pairs of points, as many as the seams have on the piece; the seams sides of the pieces.
fn check_finish(engine: &Engine, view: &PatternView, geometry: &[f32], what: &str) {
    let mut boxes: Vec<[f64; 4]> = Vec::new();
    for piece in &view.pieces {
        let id = piece.id.0;
        let outline = points(geometry, piece.outline);
        let cut = points(geometry, piece.cut_line);
        assert!(cut.len() >= 4, "{what}: piece {id} has a cut line");
        assert_eq!(cut[0], cut[cut.len() - 1], "{what}: closed");
        assert!(signed_area(&cut) < 0.0, "{what}: counter-clockwise");
        assert_eq!(piece.refused, None, "{what}: piece {id}");
        for &p in &outline {
            assert!(
                inside(&cut, p) || distance_to(&cut, p) < 1e-2,
                "{what}: piece {id}: the outline point {p} is outside the cut line"
            );
        }
        // The frame: the origin at the top left of the box of the cut line.
        let (mut lo, mut hi) = (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN));
        for &p in cut.iter().chain(&outline) {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        assert!(lo.abs().max_element() < 1e-3, "{what}: origin {lo}");
        let at = DVec2::new(f64::from(piece.at_mm[0]), f64::from(piece.at_mm[1]));
        assert!(at.min_element() >= -1e-3, "{what}");
        let far = at + hi;
        assert!(
            far.x <= f64::from(view.table_mm[0]) + 1e-2
                && far.y <= f64::from(view.table_mm[1]) + 1e-2,
            "{what}: piece {id} beyond the table"
        );
        boxes.push([at.x, at.y, far.x, far.y]);
        // Notches: whole pairs of points, inside the cut line or on it.
        assert_eq!(piece.notches.count % 2, 0, "{what}");
        for p in points(geometry, piece.notches) {
            assert!(
                inside(&cut, p) || distance_to(&cut, p) < 1e-2,
                "{what}: notch outside the cut line"
            );
        }
        let grain = points(geometry, piece.grain);
        assert_eq!(grain.len(), 2, "{what}");
        assert!(grain.iter().all(|&p| inside(&outline, p)), "{what}: grain");
    }
    // The cut lines at least 15 mm apart (the gap of the print).
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[i + 1..] {
            let apart = a[2] + 15.0 <= b[0] + 1e-2
                || b[2] + 15.0 <= a[0] + 1e-2
                || a[3] + 15.0 <= b[1] + 1e-2
                || b[3] + 15.0 <= a[1] + 1e-2;
            assert!(apart, "{what}: cut lines too near: {a:?} {b:?}");
        }
    }
    // The seams: the letters in order, every side an edge of a piece on the table.
    for (k, seam) in view.seams.iter().enumerate() {
        assert_eq!(seam.label as usize, k, "{what}: letters in order");
        for side in seam.sides {
            let piece = piece_view(view, side.piece);
            let edge = &piece.edges[side.edge as usize];
            let kind = match seam.kind {
                SeamKind::Join => PatternEdgeKind::Seam,
                SeamKind::Dart => PatternEdgeKind::Dart,
            };
            assert_eq!(edge.kind, kind, "{what}: seam {k}");
        }
        if seam.kind == SeamKind::Dart {
            assert_eq!(seam.sides[0].piece, seam.sides[1].piece, "{what}");
        }
    }
    // The notches of the scene: those of the seams, in pairs.
    let scene = &engine.scene().pattern;
    let table = scene.seams();
    let ids: Vec<PieceId> = scene.seam_pieces().collect();
    for (k, &id) in ids.iter().enumerate() {
        let piece = piece_view(view, id);
        assert_eq!(
            piece.notches.count as usize,
            2 * table.notches_of(k).len(),
            "{what}: piece {} draws every notch",
            id.0
        );
    }
    for (n, notch) in table.notches.iter().enumerate() {
        // A centre sewn to the mirrored copy has its notches once, on the piece: the copy
        // has the same (M3-T14).
        let twin = table.seams[notch.seam as usize].sides[1].twin;
        if notch.kind == NotchKind::Along && !twin {
            assert_ne!(notch.mate, NO_NOTCH, "{what}");
            let mate = &table.notches[notch.mate as usize];
            assert_eq!(mate.mate as usize, n, "{what}: pairs");
            assert_eq!(mate.seam, notch.seam, "{what}");
        }
    }
    for seam in &table.seams {
        let diff = seam.diff_mm();
        assert!(
            diff.abs() < 0.1,
            "{what}: seam {} differs by {diff}",
            seam.label
        );
    }
}

#[test]
fn reference_garments_are_finished_at_three_sizes() {
    for garment in Garment::ALL {
        for size in CHECK_SIZES {
            let what = format!("{garment:?} {size}");
            let mut engine = garment_at(garment, size);
            // The skirt: the side and the dart of the back (the front has none, M2 review).
            let letters = match garment {
                Garment::Skirt => 2,
                Garment::Bodice => 8,
            };
            let (view, geometry) = table(&mut engine);
            assert_eq!(view.seams.len(), letters, "{what}: letters");
            check_finish(&engine, &view, &geometry, &what);
            assert!(
                view.pieces.iter().all(|p| p.edges.iter().any(|e| e.hem)),
                "{what}: every piece has a hem"
            );
            assert!(view.seams.iter().all(|s| s.diff_mm.is_none()), "{what}");
            if garment == Garment::Bodice {
                // The default margins: 10 mm everywhere but the lips.
                for p in &view.pieces {
                    for e in &p.edges {
                        let mm = if e.kind == PatternEdgeKind::Dart {
                            0.0
                        } else {
                            10.0
                        };
                        assert_eq!(e.allowance_mm, mm, "{what}");
                    }
                }
                continue;
            }
            // The skirt as it is sewn, lengthened to the knee.
            let before = seam_lengths(&view);
            sew_skirt(&mut engine);
            let hem = hem_curve(&view);
            edit(
                &mut engine,
                Edit::SetCurveDrop {
                    curve: hem,
                    mm: DROP_MM,
                },
                7100,
            );
            let (view, geometry) = table(&mut engine);
            check_finish(&engine, &view, &geometry, &format!("{what} sewn"));
            assert_eq!(view.seams.len(), letters, "{what}: the same letters");
            assert!(view.seams.iter().all(|s| s.diff_mm.is_none()), "{what}");
            let after = seam_lengths(&view);
            let mut grown = 0;
            for (k, (a, b)) in before.iter().zip(&after).enumerate() {
                let growth = [b[0] - a[0], b[1] - a[1]];
                if growth[0].abs() < 1e-6 && growth[1].abs() < 1e-6 {
                    continue;
                }
                grown += 1;
                assert_eq!(view.seams[k].kind, SeamKind::Join, "{what}: the side");
                for g in growth {
                    assert!((g - DROP_MM).abs() < 1e-3, "{what}: seam {k} grew {g}");
                }
            }
            assert_eq!(grown, 1, "{what}: the side seam grows");
            for p in &view.pieces {
                for e in p.edges.iter().filter(|e| e.hem) {
                    assert_eq!(e.drop_mm, DROP_MM, "{what}");
                    assert_eq!(e.allowance_mm, HEM_MM, "{what}");
                }
            }
            println!(
                "{what}: table {:?} mm, seams {:?}",
                view.table_mm,
                after
                    .iter()
                    .map(|s| format!("{:.3}/{:.3}", s[0], s[1]))
                    .collect::<Vec<_>>()
            );
        }
    }
}

/// The counters of the scene: flattenings, seam tables, and per piece lengthenings and cut
/// lines.
fn counters(engine: &Engine) -> (u64, u64, Vec<(u64, u64)>) {
    let scene = &engine.scene().pattern;
    let pieces = engine
        .document()
        .pieces
        .ids()
        .iter()
        .map(|&id| scene.piece_finishes(id))
        .collect();
    (scene.flattens(), scene.seam_tables(), pieces)
}

#[test]
fn a_margin_draws_again_only_its_cut_line_and_a_drop_only_the_pieces_along_it() {
    let mut engine = garment_at(Garment::Skirt, GOLDEN_SIZE);
    let (view, geometry) = table(&mut engine);
    let (flattens, seams, pieces) = counters(&engine);
    let front = view.pieces[0].id;
    let side = view.pieces[0]
        .edges
        .iter()
        .find(|e| e.kind == PatternEdgeKind::Seam)
        .expect("a side")
        .curve;
    edit(
        &mut engine,
        Edit::SetEdgeAllowance {
            edge: EdgeKey {
                piece: front,
                curve: side,
            },
            mm: Some(15.0),
        },
        1,
    );
    let (f, s, p) = counters(&engine);
    assert_eq!((f, s), (flattens, seams), "no flattening, no seams");
    assert_eq!(p[0], (pieces[0].0, pieces[0].1 + 1), "the front cut again");
    assert_eq!(p[1], pieces[1], "the back untouched");
    let (after, after_geometry) = table(&mut engine);
    let cut = |v: &PatternView, g: &[f32]| points(g, v.pieces[0].cut_line);
    assert_ne!(
        cut(&after, &after_geometry),
        cut(&view, &geometry),
        "the cut line moved"
    );

    // A drop: both pieces have the hem line; lengthened and cut again, seams found again.
    let hem = hem_curve(&view);
    edit(
        &mut engine,
        Edit::SetCurveDrop {
            curve: hem,
            mm: 100.0,
        },
        2,
    );
    let (f2, s2, p2) = counters(&engine);
    assert_eq!(f2, flattens, "no flattening");
    assert_eq!(s2, s + 1, "the seams once");
    for (a, b) in p.iter().zip(&p2) {
        assert_eq!(*b, (a.0 + 1, a.1 + 1), "lengthened and cut once");
    }
    // A drop along a line with no hem (the side): nothing.
    edit(
        &mut engine,
        Edit::SetCurveDrop {
            curve: side,
            mm: 100.0,
        },
        3,
    );
    assert_eq!(counters(&engine), (f2, s2, p2), "a line without a hem");
}

/// Sends a pointer of the table, then a frame.
fn table_pointer(
    engine: &mut Engine,
    phase: PointerPhase,
    at: DVec2,
    target: PatternTarget,
    gesture: u32,
) {
    #[allow(clippy::cast_possible_truncation)]
    let at_mm = [at.x as f32, at.y as f32];
    engine.submit(Command::PatternPointer {
        phase,
        gesture: GestureId(gesture),
        at_mm,
        target,
    });
    engine.process();
}

/// The table point of the middle of the first stretch of `piece` along `curve`, and the
/// outward normal there.
fn on_edge(engine: &Engine, piece: PieceId, curve: CurveId) -> (DVec2, DVec2) {
    let view = engine.scene().pattern.view();
    let geometry = engine.pattern_geometry();
    let shown = piece_view(view, piece);
    let stretch = shown
        .edges
        .iter()
        .find(|e| e.curve == curve && e.kind != PatternEdgeKind::Dart)
        .expect("a stretch");
    let at = DVec2::new(f64::from(shown.at_mm[0]), f64::from(shown.at_mm[1]));
    let mid = stretch.span.offset + (stretch.span.count - 1) / 2;
    let (from, to) = (at + point(geometry, mid), at + point(geometry, mid + 1));
    let along = (to - from).normalize();
    (from.midpoint(to), DVec2::new(-along.y, along.x))
}

/// Where the outline of every piece is on the table: `atMm` plus its points.
fn outlines_on_table(engine: &Engine) -> Vec<Vec<DVec2>> {
    let view = engine.scene().pattern.view();
    let geometry = engine.pattern_geometry();
    view.pieces
        .iter()
        .map(|p| {
            let at = DVec2::new(f64::from(p.at_mm[0]), f64::from(p.at_mm[1]));
            points(geometry, p.outline)
                .into_iter()
                .map(|q| at + q)
                .collect()
        })
        .collect()
}

/// The points of the outlines on the table that a drag of the hem must not move, piece by
/// piece and stretch by stretch in the order of `shape` (whose stretches say which are hems:
/// they are read before any drop, so they do not change while it is dragged): every point
/// of a stretch that is not a hem but for the end it shares with a hem, from the end away
/// from the hem (a stretch that meets the hem grows at that end, and may get a point there).
fn still_points(engine: &Engine, shape: &PatternView) -> Vec<Vec<Vec<DVec2>>> {
    let view = engine.scene().pattern.view();
    let geometry = engine.pattern_geometry();
    shape
        .pieces
        .iter()
        .map(|p| {
            let now = piece_view(view, p.id);
            let at = DVec2::new(f64::from(now.at_mm[0]), f64::from(now.at_mm[1]));
            let n = now.edges.len();
            assert_eq!(n, p.edges.len(), "the same stretches");
            let mut out = Vec::new();
            for (i, e) in now.edges.iter().enumerate() {
                if p.edges[i].hem {
                    continue;
                }
                let mut pts: Vec<DVec2> =
                    points(geometry, e.span).iter().map(|q| at + *q).collect();
                if p.edges[(i + n - 1) % n].hem {
                    pts.reverse();
                    pts.pop();
                } else if p.edges[(i + 1) % n].hem {
                    pts.pop();
                }
                out.push(pts);
            }
            assert!(
                out.iter().map(Vec::len).sum::<usize>() > 10,
                "{:?}: points to watch",
                p.id
            );
            out
        })
        .collect()
}

#[test]
fn the_margin_and_the_hem_dragged_on_the_table_follow_at_every_frame() {
    let mut engine = garment_at(Garment::Skirt, GOLDEN_SIZE);
    let fresh_view = table(&mut engine).0;
    let flattens = engine.scene().pattern.flattens();
    let front = fresh_view.pieces[0].id;
    // The margin of the centre front... any stretch: the first seam.
    let side = fresh_view.pieces[0]
        .edges
        .iter()
        .find(|e| e.kind == PatternEdgeKind::Seam)
        .expect("a side")
        .curve;
    let edge = EdgeKey {
        piece: front,
        curve: side,
    };
    let target = PatternTarget::Margin {
        piece: front,
        curve: side,
    };
    let (at, out) = on_edge(&engine, front, side);
    let still = outlines_on_table(&engine);
    let steps = engine.history().undo_steps();
    let cuts = engine.scene().pattern.cut_lines();
    table_pointer(&mut engine, PointerPhase::Down, at + 5.0 * out, target, 1);
    let mut last_cut = engine.pattern_geometry().to_vec();
    for mm in 11..=15 {
        table_pointer(
            &mut engine,
            PointerPhase::Move,
            at + (f64::from(mm) - 5.0) * out,
            target,
            1,
        );
        let view = engine.scene().pattern.view();
        let e = piece_view(view, front)
            .edges
            .iter()
            .find(|e| e.curve == side)
            .expect("the side");
        assert_eq!(e.allowance_mm, f64::from(mm), "the value follows");
        assert_eq!(engine.document().edges.allowance(edge), f64::from(mm));
        assert_ne!(
            engine.pattern_geometry(),
            &last_cut[..],
            "the cut line follows"
        );
        last_cut = engine.pattern_geometry().to_vec();
        // Nothing moves under the finger.
        let now = outlines_on_table(&engine);
        for (a, b) in still.iter().zip(&now) {
            for (p, q) in a.iter().zip(b) {
                assert!(p.distance(*q) < 1e-3, "a piece moved during the drag");
            }
        }
    }
    assert_eq!(
        engine.scene().pattern.cut_lines(),
        cuts + 5,
        "one cut line per step, of the front only"
    );
    table_pointer(&mut engine, PointerPhase::Up, at + 10.0 * out, target, 1);
    assert_eq!(engine.document().edges.allowance(edge), 15.0);
    assert_eq!(engine.history().undo_steps(), steps + 1, "one step");
    assert_eq!(
        engine.scene().pattern.flattens(),
        flattens,
        "nothing flattened"
    );
    let (view, geometry) = table(&mut engine);
    check_finish(&engine, &view, &geometry, "after the margin");
    drag_the_hem(&mut engine, &view, flattens);
    let hem = hem_curve(&view);

    // Undo twice: the table of a new engine with the document as it was.
    engine.submit(Command::Undo {});
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(engine.document().edges.drop(hem), 0.0);
    assert_eq!(engine.document().edges.allowance(edge), 10.0);
    same_as_new(&mut engine, "undo");
}

/// The hem of the back of the skirt dragged down 400 mm in frames of 50: the side grows the
/// same on both pieces at every frame, nothing moves, nothing is flattened.
fn drag_the_hem(engine: &mut Engine, view: &PatternView, flattens: u64) {
    let back = view.pieces[1].id;
    let hem = hem_curve(view);
    let target = PatternTarget::Edge {
        piece: back,
        curve: hem,
    };
    let (at, _) = on_edge(engine, back, hem);
    let before = seam_lengths(view);
    let side_seam = view
        .seams
        .iter()
        .position(|s| s.kind == SeamKind::Join)
        .expect("the side seam");
    table_pointer(engine, PointerPhase::Down, at, target, 2);
    let still = still_points(engine, view);
    for k in 1..=8 {
        let dy = 50.0 * f64::from(k);
        table_pointer(
            engine,
            PointerPhase::Move,
            at + DVec2::new(3.0, dy + 1.0),
            target,
            2,
        );
        let view = engine.scene().pattern.view();
        for p in &view.pieces {
            for e in p.edges.iter().filter(|e| e.hem) {
                assert_eq!(e.drop_mm, dy, "the drop follows");
            }
        }
        let lens = seam_lengths(view)[side_seam];
        for (now, was) in lens.iter().zip(before[side_seam]) {
            assert!(
                (now - was - dy).abs() < 1e-3,
                "the side grows by {dy}: {now}"
            );
        }
        // Every point that is not on the hem stays where it was: the stretches away from the
        // hem whole, those that end on it but for that end (it goes down with the hem). Not
        // `outline[0]`: where the outline starts is not "the top" (the back of the skirt
        // starts on the hem at 44 and 54, and at 38 since the asset was mended, `fe9dcd6`).
        let now = still_points(engine, view);
        assert_eq!(still.len(), now.len());
        for ((a, b), p) in still.iter().zip(&now).zip(&view.pieces) {
            for (j, (ea, eb)) in a.iter().zip(b).enumerate() {
                assert!(eb.len() >= ea.len(), "{:?}: stretch {j} lost points", p.id);
                for (k, (p0, p1)) in ea.iter().zip(eb).enumerate() {
                    assert!(
                        p0.distance(*p1) < 1e-3,
                        "{:?}: point {k} of stretch {j}, away from the hem, moved during the drag",
                        p.id
                    );
                }
            }
        }
    }
    table_pointer(
        engine,
        PointerPhase::Up,
        at + DVec2::new(0.0, 401.0),
        target,
        2,
    );
    assert_eq!(engine.document().edges.drop(hem), 400.0);
    assert_eq!(
        engine.scene().pattern.flattens(),
        flattens,
        "nothing flattened"
    );
    let (view, geometry) = table(engine);
    check_finish(engine, &view, &geometry, "after the hem");
}

/// The table of `engine` is that of a new engine with its document and body, bit for bit.
fn same_as_new(engine: &mut Engine, what: &str) {
    let mut fresh = Engine::new();
    let json = serde_json::to_string(engine.document()).expect("a document");
    fresh.submit(Command::LoadDocument { json });
    fresh.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut fresh);
    let (mut a, ga) = table(engine);
    let (b, gb) = table(&mut fresh);
    a.revision = b.revision;
    assert_eq!(a, b, "{what}: the view");
    assert!(ga == gb, "{what}: the geometry");
}

#[test]
fn a_new_size_finishes_the_pieces_as_a_new_engine() {
    let mut engine = garment_at(Garment::Skirt, GOLDEN_SIZE);
    sew_skirt(&mut engine);
    let hem = hem_curve(&table(&mut engine).0);
    edit(
        &mut engine,
        Edit::SetCurveDrop {
            curve: hem,
            mm: DROP_MM,
        },
        1,
    );
    apply_size(&mut engine, 54, 2);
    settle(&mut engine);
    same_as_new(&mut engine, "size 54");
    let (view, geometry) = table(&mut engine);
    check_finish(&engine, &view, &geometry, "size 54");
}

/// The ease of the garment (M3-T31a) is a new working surface, as a new size: with margins,
/// the hem lengthened and its fan opened, an ease dragged frame by frame, a size, another
/// ease, a fan, and undo across them all finish the pieces as a new engine. The ease is the
/// probe of `test-util` (an offset along the normals) or the true one, so that the
/// state the finish keeps from one update to the next (M3-c-1, "Per la tappa D", 3) sees a
/// body that truly moves.
fn an_ease_finishes_the_pieces_as_a_new_engine_with(probe: bool) {
    mou_core::scene::body::test_util::set_probe_ease(probe);
    let mut engine = garment_at(Garment::Skirt, GOLDEN_SIZE);
    sew_skirt(&mut engine);
    let hem = hem_curve(&table(&mut engine).0);
    edit(
        &mut engine,
        Edit::SetCurveDrop {
            curve: hem,
            mm: DROP_MM,
        },
        1,
    );
    let fan = |engine: &mut Engine, deg, gesture| {
        let edit = Edit::SetHemFan {
            curve: hem,
            deg: Some(deg),
        };
        engine
            .apply_line_edit(edit.clone(), Some(GestureId(gesture)), edit.label())
            .expect("a fan of the hem");
        engine.submit(Command::EndGesture {
            gesture: GestureId(gesture),
        });
        settle(engine);
    };
    fan(&mut engine, 60.0, 2);
    same_as_new(&mut engine, "fan 60");
    let before = table(&mut engine);
    // A drag of the slider: one gesture, a frame each, let go.
    for mm in [1.0, 3.5, 7.0, 10.0] {
        engine.submit(Command::Edit {
            edit: Edit::SetEase { mm },
            gesture: Some(GestureId(3)),
        });
        engine.process();
    }
    engine.submit(Command::EndGesture {
        gesture: GestureId(3),
    });
    settle(&mut engine);
    same_as_new(&mut engine, "ease 10");
    let (view, geometry) = table(&mut engine);
    assert!(geometry != before.1, "the probe moves the pieces");
    check_finish(&engine, &view, &geometry, "ease 10");
    apply_size(&mut engine, 54, 4);
    settle(&mut engine);
    same_as_new(&mut engine, "ease 10, size 54");
    edit(&mut engine, Edit::SetEase { mm: 20.0 }, 5);
    same_as_new(&mut engine, "ease 20");
    fan(&mut engine, 90.0, 6);
    same_as_new(&mut engine, "ease 20, fan 90");
    let (view, geometry) = table(&mut engine);
    check_finish(&engine, &view, &geometry, "ease 20, fan 90");
    for k in 0..4 {
        engine.submit(Command::Undo {});
        settle(&mut engine);
        same_as_new(&mut engine, &format!("undo {k}"));
    }
    // Back to no ease at the size of the start: the table of before, bit for bit.
    assert_eq!(engine.document().fit.ease_mm, 0.0);
    let (mut back, geometry) = table(&mut engine);
    back.revision = before.0.revision;
    assert_eq!(back, before.0, "undone: the view");
    assert!(geometry == before.1, "undone: the geometry");
}

#[test]
fn a_hem_that_would_cross_stops_at_the_last_drop_that_fits() {
    // The trousers at 54: the sides of the front meet below 577 mm. (A bodice let down over the hips
    // is cut to go round them, `hem_cover.rs`; the hem of a leg goes on as its sides do.)
    let mut engine = trousers_at(54);
    let (view, _) = table(&mut engine);
    let hem = hem_curve(&view);
    let front = view.pieces[0].id;
    let target = PatternTarget::Edge {
        piece: front,
        curve: hem,
    };
    let (at, _) = on_edge(&engine, front, hem);
    let steps = engine.history().undo_steps();
    table_pointer(&mut engine, PointerPhase::Down, at, target, 1);
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + DVec2::new(0.0, 300.0),
        target,
        1,
    );
    assert_eq!(engine.document().edges.drop(hem), 300.0);
    assert_eq!(
        piece_view(engine.scene().pattern.view(), front).refused,
        None
    );
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + DVec2::new(0.0, 900.0),
        target,
        1,
    );
    let held = engine.document().edges.drop(hem);
    println!("trousers 54: the hem drag stops at {held} mm");
    assert!(
        (330.0..900.0).contains(&held),
        "the drag stops before the crossing: {held}"
    );
    let refused = piece_view(engine.scene().pattern.view(), front).refused;
    assert_eq!(
        refused,
        Some(PatternRefusal::HemCrossing {
            curve: hem,
            piece: front
        }),
        "and says why"
    );
    let back = engine.scene().pattern.view().pieces[1].id;
    assert_eq!(
        piece_view(engine.scene().pattern.view(), back).refused,
        refused,
        "and so does the back, which shares the line"
    );
    // Back up: it follows again, and the line goes.
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + DVec2::new(0.0, 320.0),
        target,
        1,
    );
    assert_eq!(engine.document().edges.drop(hem), 320.0);
    assert_eq!(
        piece_view(engine.scene().pattern.view(), front).refused,
        None
    );
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + DVec2::new(0.0, 2000.0),
        target,
        1,
    );
    table_pointer(
        &mut engine,
        PointerPhase::Up,
        at + DVec2::new(0.0, 2000.0),
        target,
        1,
    );
    assert_eq!(
        engine.document().edges.drop(hem),
        held,
        "kept at the last fit"
    );
    assert_eq!(engine.history().undo_steps(), steps + 1);
    let (view, _) = table(&mut engine);
    assert_eq!(piece_view(&view, front).refused, None, "gone at the up");
    same_as_new(&mut engine, "trousers 54 held");

    dragged_from_the_back(&mut engine, hem, front, view.pieces[1].id, held);
    drops_that_do_not_fit(&mut engine, hem, front, held);
}

/// Dragged from the back, which would take more, the hem of the trousers at 54 stops at the
/// same drop `held` as from the front: the last that fits for every piece of the line (M2
/// review G1).
fn dragged_from_the_back(
    engine: &mut Engine,
    hem: CurveId,
    front: PieceId,
    back: PieceId,
    held: f64,
) {
    let back_target = PatternTarget::Edge {
        piece: back,
        curve: hem,
    };
    let (at, _) = on_edge(engine, back, hem);
    table_pointer(engine, PointerPhase::Down, at, back_target, 4);
    table_pointer(
        engine,
        PointerPhase::Move,
        at + DVec2::new(0.0, 300.0),
        back_target,
        4,
    );
    assert_eq!(engine.document().edges.drop(hem), held, "from the back too");
    assert_eq!(
        piece_view(engine.scene().pattern.view(), back).refused,
        Some(PatternRefusal::HemCrossing {
            curve: hem,
            piece: front
        }),
        "the back says the front stops it"
    );
    table_pointer(
        engine,
        PointerPhase::Up,
        at + DVec2::new(0.0, 300.0),
        back_target,
        4,
    );
    assert_eq!(engine.document().edges.drop(hem), held);
}

/// Drops set in the document that do not fit the front of the trousers at 54: `held` + 5 mm
/// (one step more than the drag allowed), then 800 mm. A drop holds for every piece of its
/// line or for none (M2 review G1): front and back are drawn without it, both say the front
/// refuses it, every seam matches, and the print stops.
fn drops_that_do_not_fit(engine: &mut Engine, hem: CurveId, front: PieceId, held: f64) {
    let refused = Some(PatternRefusal::HemCrossing {
        curve: hem,
        piece: front,
    });
    for (mm, gesture) in [(held + 5.0, 3), (800.0, 2)] {
        edit(engine, Edit::SetCurveDrop { curve: hem, mm }, gesture);
        let (view, _) = table(engine);
        for p in &view.pieces {
            assert_eq!(p.refused, refused, "{mm} mm: piece {:?}", p.id);
            assert!(p.cut_line.count > 0, "still cut");
            let hem_len: f64 = p
                .edges
                .iter()
                .filter(|e| e.hem && e.curve == hem)
                .map(|e| e.drop_mm)
                .sum();
            assert!(hem_len > 0.0, "the drop stays in the document");
        }
        assert!(
            view.seams.iter().all(|s| s.diff_mm.is_none()),
            "{mm} mm: no seam differs: {:?}",
            view.seams
        );
        engine.submit(Command::ExportPdf {
            paper: mou_core::Paper::A4,
            title: None,
            sizes: Box::default(),
        });
        engine.process();
        let json = engine.write_update_json().expect("an update").to_owned();
        let update: UiUpdate = serde_json::from_str(&json).expect("an update");
        let blocked = update.events.into_iter().any(|e| {
            matches!(
                e,
                mou_core::Event::CommandRejected {
                    print: Some(mou_core::NotPrintable::HemRefused { curve, piece }),
                    ..
                } if curve == hem && piece == front
            )
        });
        assert!(blocked, "{mm} mm: the print stops");
    }
    same_as_new(engine, "a drop that does not fit");
}

/// The handle of the opening of `piece` along `curve` at its last end, as the table shows it
/// (the last point of the last stretch that can be opened), and the unit direction of the
/// edge there, outwards.
fn spread_handle(engine: &Engine, piece: PieceId, curve: CurveId) -> (DVec2, DVec2) {
    let view = engine.scene().pattern.view();
    let geometry = engine.pattern_geometry();
    let shown = piece_view(view, piece);
    let stretch = shown
        .edges
        .iter()
        .rfind(|e| {
            e.curve == curve && matches!(e.kind, PatternEdgeKind::Free | PatternEdgeKind::Seam)
        })
        .expect("a stretch to open");
    let at = DVec2::new(f64::from(shown.at_mm[0]), f64::from(shown.at_mm[1]));
    let last = stretch.span.offset + stretch.span.count - 1;
    let (end, inner) = (at + point(geometry, last), at + point(geometry, last - 1));
    (end, (end - inner).normalize())
}

/// The point at half the length of the stretches of `piece` along `curve`, on the table.
fn hem_middle(engine: &Engine, piece: PieceId, curve: CurveId) -> DVec2 {
    let view = engine.scene().pattern.view();
    let geometry = engine.pattern_geometry();
    let shown = piece_view(view, piece);
    let at = DVec2::new(f64::from(shown.at_mm[0]), f64::from(shown.at_mm[1]));
    let line: Vec<DVec2> = shown
        .edges
        .iter()
        .filter(|e| e.curve == curve)
        .flat_map(|e| points(geometry, e.span))
        .map(|p| at + p)
        .collect();
    let total: f64 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut left = total / 2.0;
    for w in line.windows(2) {
        let d = w[0].distance(w[1]);
        if d >= left && d > 0.0 {
            return w[0].lerp(w[1], left / d);
        }
        left -= d;
    }
    line[line.len() - 1]
}

/// The fan of the hem line of the document (D59), if any.
fn fan_of(engine: &Engine, curve: CurveId) -> Option<f64> {
    engine.document().edges.fan(curve)
}

/// The ratio of the document of the edge of `piece` along `curve`.
fn ratio_of(engine: &Engine, piece: PieceId, curve: CurveId) -> f64 {
    engine.document().edges.spread(EdgeKey { piece, curve })
}

/// The first stretch of `piece` along `curve` the line opens (free or a seam), as shown.
fn opened_stretch(view: &PatternView, piece: PieceId, curve: CurveId) -> mou_core::PatternEdgeView {
    *piece_view(view, piece)
        .edges
        .iter()
        .find(|e| {
            e.curve == curve && matches!(e.kind, PatternEdgeKind::Free | PatternEdgeKind::Seam)
        })
        .expect("a stretch to open")
}

/// A tap on the table at `at` (`down`, a jiggle of a millimetre, `up`), as a finger on a
/// handle drawn larger than its point.
fn tap(engine: &mut Engine, at: DVec2, dir: DVec2, target: PatternTarget, gesture: u32) {
    table_pointer(engine, PointerPhase::Down, at, target, gesture);
    table_pointer(engine, PointerPhase::Move, at + dir, target, gesture);
    table_pointer(engine, PointerPhase::Up, at, target, gesture);
}

/// The hem of the skirt opened by dragging the handle at the end of the front's hem (D59):
/// at every frame one fan for the line (a single entry of the history whatever the frames),
/// the ratios of the document untouched, each piece shown at the fan within 0.01° or
/// refused as a whole line, nothing flattened, nothing laid out again; closed and the
/// multiples of 45° catch the finger; back to the start no setting and no step; released,
/// one step; the double tap closes the line in one step, and its undo gives the fan back.
#[test]
#[allow(clippy::too_many_lines, clippy::float_cmp)]
fn the_fan_dragged_on_the_table_follows_at_every_frame() {
    let mut engine = garment_at(Garment::Skirt, GOLDEN_SIZE);
    let (view, _) = table(&mut engine);
    let hem = hem_curve(&view);
    let front = view.pieces[0].id;
    let back = view.pieces[1].id;
    let flattens = engine.scene().pattern.flattens();
    let steps = engine.history().undo_steps();
    let entries = engine.history().undo_len();
    let target = PatternTarget::Spread {
        edge: EdgeKey {
            piece: front,
            curve: hem,
        },
        end: mou_core::EdgeEnd::Last,
    };
    let (at, dir) = spread_handle(&engine, front, hem);
    let still = [
        hem_middle(&engine, front, hem),
        hem_middle(&engine, back, hem),
    ];
    table_pointer(&mut engine, PointerPhase::Down, at, target, 1);
    let mut seen = Vec::new();
    for k in 0..=120 {
        let travel = 5.0 * f64::from(k);
        table_pointer(
            &mut engine,
            PointerPhase::Move,
            at + travel * dir,
            target,
            1,
        );
        let fan = fan_of(&engine, hem);
        if travel <= 5.0 {
            assert_eq!(fan, None, "{travel} mm: closed catches the finger");
        }
        for piece in [front, back] {
            assert_eq!(ratio_of(&engine, piece, hem), 1.0, "{travel} mm: no ratio");
        }
        for (piece, was) in [front, back].iter().zip(&still) {
            let now = hem_middle(&engine, *piece, hem);
            assert!(
                now.distance(*was) < 1.0 + 0.02 * travel,
                "{travel} mm: {piece:?} moved on the table, {was} → {now}"
            );
        }
        let view = engine.scene().pattern.view();
        let mut shown = Vec::new();
        for piece in [front, back] {
            let e = opened_stretch(view, piece, hem);
            assert_eq!(
                e.asked,
                fan.map(|deg| SpreadAsk::Fan { deg }),
                "{travel} mm: {piece:?} asked"
            );
            let refused = matches!(
                piece_view(view, piece).refused,
                Some(PatternRefusal::SpreadRefused { curve, .. }) if curve == hem
            );
            match fan {
                Some(deg) if !refused && e.spread > 1.0 => assert!(
                    (e.turn_deg - deg).abs() <= 0.01,
                    "{travel} mm: {piece:?} at {}° for {deg}°",
                    e.turn_deg
                ),
                // Closed with the fan it has, which is the fan asked or more (M3 review C, M2).
                Some(deg) if !refused => assert!(
                    e.spread == 1.0 && e.turn_deg >= deg - 0.01,
                    "{travel} mm: {e:?}"
                ),
                _ => assert_eq!((e.spread, e.turn_deg), (1.0, 0.0), "{travel} mm: {e:?}"),
            }
            // Two mirrored pairs: the garment turns by the fans of the four pieces of fabric
            // (D59-bis), a piece left closed by the fan it has (M3 review C, M2).
            if fan.is_some() && !refused {
                let truly = true_wheel(view, hem);
                assert!(
                    (e.wheel_deg - truly).abs() <= 1e-9,
                    "{travel} mm: the garment at {}° for {truly}°",
                    e.wheel_deg
                );
            }
            shown.push((refused, e.spread));
        }
        // A line opens on every piece or on none.
        assert_eq!(shown[0].0, shown[1].0, "{travel} mm: {shown:?}");
        seen.push((travel, fan, shown));
        assert_eq!(
            engine.history().undo_len(),
            entries + usize::from(fan.is_some()),
            "{travel} mm: one entry"
        );
        assert_eq!(
            engine.scene().pattern.flattens(),
            flattens,
            "nothing flattened"
        );
    }
    println!("the hem of the skirt dragged: {seen:?}");
    // The quarters of the garment (four pieces of fabric: fans of 22.5° to 90°) hold the
    // finger for some frames, at exactly that fan; 135° does not (D59-bis).
    for deg in [22.5, 45.0, 67.5, 90.0] {
        let held = seen.iter().filter(|s| s.1 == Some(deg)).count();
        assert!(held >= 2, "{deg}° catches the finger: {held} frames");
    }
    assert!(seen.iter().filter(|s| s.1 == Some(135.0)).count() <= 1);
    // Back to the start: nothing set, nothing to undo; then out again and released: one step.
    table_pointer(&mut engine, PointerPhase::Move, at, target, 1);
    assert_eq!(fan_of(&engine, hem), None);
    assert_eq!(
        engine.history().undo_len(),
        entries,
        "back to the start: no entry"
    );
    table_pointer(&mut engine, PointerPhase::Move, at + 150.0 * dir, target, 1);
    table_pointer(&mut engine, PointerPhase::Up, at + 150.0 * dir, target, 1);
    let opened = fan_of(&engine, hem).expect("released open");
    assert_eq!(engine.history().undo_steps(), steps + 1, "one step");
    settle(&mut engine);
    same_as_new(&mut engine, "the hem opened by a drag");
    // The double tap of the UI: the whole line closed, one step; undone, the same fan.
    edit(&mut engine, spread_edit(back, hem, None), 2);
    assert_eq!(fan_of(&engine, hem), None);
    assert_eq!(engine.history().undo_steps(), steps + 2, "one step");
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(
        fan_of(&engine, hem),
        Some(opened),
        "undone: the line open again"
    );
    assert_eq!(
        engine.scene().pattern.flattens(),
        flattens,
        "nothing flattened"
    );
    same_as_new(&mut engine, "undo of the double tap");
}

fn spread_edit(piece: PieceId, curve: CurveId, ratio: Option<f64>) -> Edit {
    Edit::SetEdgeSpread {
        edge: EdgeKey { piece, curve },
        ratio,
    }
}

/// M3-T25, the bug: after a drag that stopped at a multiple of 45° (×3,82 on the table), the
/// double tap and Annulla gave back another opening (×4,18): the taps of the double tap moved
/// the value by how far the finger was from the point of the handle, and the document kept
/// what the finger asked. Now a tap on a handle changes nothing, wherever on the handle it
/// falls, and Annulla gives back what the table showed: the same fan within 0.01°, and for an
/// edge opened by a ratio the same ratio.
#[test]
#[allow(clippy::float_cmp)]
fn undo_after_the_double_tap_gives_back_what_the_table_showed() {
    let mut engine = garment_at(Garment::Skirt, GOLDEN_SIZE);
    let (view, _) = table(&mut engine);
    let hem = hem_curve(&view);
    let front = view.pieces[0].id;
    let back = view.pieces[1].id;
    let side = view.pieces[0]
        .edges
        .iter()
        .find(|e| e.kind == PatternEdgeKind::Seam)
        .expect("a side seam")
        .curve;
    // The hem, to 45°: dragged until the multiple catches the finger, released there.
    let edge = EdgeKey {
        piece: front,
        curve: hem,
    };
    let target = PatternTarget::Spread {
        edge,
        end: mou_core::EdgeEnd::Last,
    };
    let (at, dir) = spread_handle(&engine, front, hem);
    table_pointer(&mut engine, PointerPhase::Down, at, target, 1);
    let mut travel = 0.0;
    while fan_of(&engine, hem) != Some(45.0) {
        travel += 2.0;
        assert!(travel < 800.0, "45° never caught the finger");
        table_pointer(
            &mut engine,
            PointerPhase::Move,
            at + travel * dir,
            target,
            1,
        );
    }
    table_pointer(&mut engine, PointerPhase::Up, at + travel * dir, target, 1);
    settle(&mut engine);
    let shown = |engine: &Engine| {
        let view = engine.scene().pattern.view();
        [front, back].map(|p| opened_stretch(view, p, hem).turn_deg)
    };
    let before = shown(&engine);
    // The double tap, the finger 25 mm off the point of the handle, outwards: two taps, then
    // the `setEdgeSpread` with `null` of the UI.
    let (at, dir) = spread_handle(&engine, front, hem);
    let off = at + 25.0 * dir;
    tap(&mut engine, off, dir, target, 2);
    tap(&mut engine, off, dir, target, 3);
    assert_eq!(fan_of(&engine, hem), Some(45.0), "a tap sets nothing");
    edit(&mut engine, spread_edit(front, hem, None), 4);
    assert_eq!(fan_of(&engine, hem), None);
    engine.submit(Command::Undo {});
    settle(&mut engine);
    let after = shown(&engine);
    assert_eq!(fan_of(&engine, hem), Some(45.0), "undone: the fan dragged");
    for (a, b) in before.iter().zip(&after) {
        assert!((a - b).abs() <= 0.01, "shown {before:?}, then {after:?}");
        assert!((b - 45.0).abs() <= 0.01, "{after:?}");
    }

    // The side seam of the front, opened by a ratio: the same.
    let target = PatternTarget::Spread {
        edge: EdgeKey {
            piece: front,
            curve: side,
        },
        end: mou_core::EdgeEnd::Last,
    };
    let (at, dir) = spread_handle(&engine, front, side);
    table_pointer(&mut engine, PointerPhase::Down, at, target, 5);
    table_pointer(&mut engine, PointerPhase::Move, at + 40.0 * dir, target, 5);
    table_pointer(&mut engine, PointerPhase::Up, at + 40.0 * dir, target, 5);
    settle(&mut engine);
    let ratio = ratio_of(&engine, front, side);
    assert!(ratio > 1.0, "the side opened: ×{ratio}");
    let (at, dir) = spread_handle(&engine, front, side);
    let off = at + 25.0 * dir;
    tap(&mut engine, off, dir, target, 6);
    tap(&mut engine, off, dir, target, 7);
    assert_eq!(ratio_of(&engine, front, side), ratio, "a tap sets nothing");
    edit(&mut engine, spread_edit(front, side, None), 8);
    assert_eq!(ratio_of(&engine, front, side), 1.0);
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(
        ratio_of(&engine, front, side),
        ratio,
        "undone: the ratio dragged"
    );
    same_as_new(&mut engine, "undone twice");
}

/// A hem with "Arriccia" on is dragged by a ratio, on every piece of its line, as before D59:
/// no fan is written.
#[test]
#[allow(clippy::float_cmp)]
fn a_gathered_hem_is_dragged_by_a_ratio() {
    let mut engine = garment_at(Garment::Skirt, GOLDEN_SIZE);
    let (view, _) = table(&mut engine);
    let hem = hem_curve(&view);
    let front = view.pieces[0].id;
    let back = view.pieces[1].id;
    let edge = EdgeKey {
        piece: front,
        curve: hem,
    };
    edit(&mut engine, Edit::SetEdgeGathered { edge, on: true }, 1);
    let target = PatternTarget::Spread {
        edge,
        end: mou_core::EdgeEnd::Last,
    };
    let (at, dir) = spread_handle(&engine, front, hem);
    table_pointer(&mut engine, PointerPhase::Down, at, target, 2);
    table_pointer(&mut engine, PointerPhase::Move, at + 60.0 * dir, target, 2);
    table_pointer(&mut engine, PointerPhase::Up, at + 60.0 * dir, target, 2);
    settle(&mut engine);
    let ratio = ratio_of(&engine, front, hem);
    assert!(ratio > 1.0, "×{ratio}");
    assert_eq!(ratio_of(&engine, back, hem), ratio, "the line");
    assert_eq!(fan_of(&engine, hem), None, "no fan");
    let view = engine.scene().pattern.view();
    let e = opened_stretch(view, front, hem);
    assert_eq!(e.asked, Some(SpreadAsk::Ratio { ratio }));
    assert!(e.gathered && e.gather.is_some(), "{e:?}");
    // The back, "Arriccia" off and no fan: its ratio is a flare.
    let e = opened_stretch(view, back, hem);
    assert_eq!(e.asked, Some(SpreadAsk::Ratio { ratio }));
    assert!(!e.gathered && e.gather.is_none(), "{e:?}");
    same_as_new(&mut engine, "a gathered hem dragged");
}

/// The skirt traced for the mirror (front on the fold, back sewn at the centre: four half
/// pieces of fabric) dragged open (D59-bis): the drag catches the finger where the garment is
/// half a circle and a whole one, the pieces at 45° and 90°.
#[test]
fn the_drag_catches_half_and_a_whole_circle_of_the_garment() {
    let mut engine = Engine::new();
    let path = golden_dir().join("gonna-piega").join("project.json");
    let json = std::fs::read_to_string(&path).expect("the folded skirt");
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    let (view, _) = table(&mut engine);
    let hem = hem_curve(&view);
    let front = view.pieces[0].id;
    let target = PatternTarget::Spread {
        edge: EdgeKey {
            piece: front,
            curve: hem,
        },
        end: mou_core::EdgeEnd::Last,
    };
    let (at, dir) = spread_handle(&engine, front, hem);
    table_pointer(&mut engine, PointerPhase::Down, at, target, 1);
    let mut seen = Vec::new();
    for k in 0..=200 {
        let travel = 4.0 * f64::from(k);
        table_pointer(
            &mut engine,
            PointerPhase::Move,
            at + travel * dir,
            target,
            1,
        );
        let view = engine.scene().pattern.view();
        let e = opened_stretch(view, front, hem);
        seen.push((travel, fan_of(&engine, hem), e.wheel_deg));
    }
    println!("the folded skirt dragged: {seen:?}");
    for (fan, wheel) in [(45.0, 180.0), (90.0, 360.0)] {
        let held: Vec<_> = seen.iter().filter(|s| s.1 == Some(fan)).collect();
        assert!(
            held.len() >= 2,
            "half and a whole circle catch the finger: {held:?}"
        );
        assert!(
            held.iter().all(|s| (s.2 - wheel).abs() <= 0.04),
            "the garment at {wheel}°: {held:?}"
        );
    }
    table_pointer(&mut engine, PointerPhase::Cancel, at, target, 1);
}

/// The circle skirt of `tests/golden/gonna-ruota/` (half a circle, fan 45°) at `size`, in the
/// pattern mode, settled.
fn circle_skirt_at(size: u32) -> Engine {
    let mut engine = Engine::new();
    let path = golden_dir().join("gonna-ruota").join("project.json");
    let json = std::fs::read_to_string(&path).expect("the circle skirt");
    engine.submit(Command::LoadDocument { json });
    if size != GOLDEN_SIZE {
        apply_size(&mut engine, size, 60);
    }
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

/// The turn of the garment along `curve` summed truly from the table: every piece with a hem
/// along it and "Arriccia" off, its fan (`turnDeg`, a piece left closed with the fan it has)
/// times its pieces of fabric.
fn true_wheel(view: &PatternView, curve: CurveId) -> f64 {
    view.pieces
        .iter()
        .filter_map(|p| {
            let e = p
                .edges
                .iter()
                .find(|e| e.hem && e.curve == curve && !e.gathered)?;
            let fold = p.edges.iter().any(|e| e.kind == PatternEdgeKind::Fold);
            let two = fold || p.copies == mou_core::Copies::MirroredPair;
            Some(if two { 2.0 } else { 1.0 } * e.turn_deg)
        })
        .sum()
}

/// The fan of the circle skirt dragged far past what its pieces take (M3 review C, M1): the
/// drag stops at the last fan every piece takes, nothing is ever refused, the skirt never
/// goes back to straight, and the document is that of the table.
#[test]
#[allow(clippy::float_cmp)]
fn the_fan_dragged_past_what_the_pieces_take_stops_at_the_last_that_fits() {
    let mut engine = circle_skirt_at(GOLDEN_SIZE);
    let (view, _) = table(&mut engine);
    let hem = hem_curve(&view);
    let front = view.pieces[0].id;
    let target = PatternTarget::Spread {
        edge: EdgeKey {
            piece: front,
            curve: hem,
        },
        end: mou_core::EdgeEnd::Last,
    };
    let (at, dir) = spread_handle(&engine, front, hem);
    table_pointer(&mut engine, PointerPhase::Down, at, target, 1);
    let mut last = fan_of(&engine, hem).expect("half a circle");
    let mut seen = Vec::new();
    for k in 1..=60 {
        let travel = 40.0 * f64::from(k);
        table_pointer(
            &mut engine,
            PointerPhase::Move,
            at + travel * dir,
            target,
            1,
        );
        let fan = fan_of(&engine, hem).expect("open");
        assert!(fan >= last, "{travel} mm: from {last}° back to {fan}°");
        last = fan;
        let view = engine.scene().pattern.view();
        for p in &view.pieces {
            assert!(
                !matches!(p.refused, Some(PatternRefusal::SpreadRefused { .. })),
                "{travel} mm, {fan}°: {:?}",
                p.refused
            );
            let e = opened_stretch(view, p.id, hem);
            assert!(e.spread > 1.0, "{travel} mm, {fan}°: straight again {e:?}");
            assert!((e.turn_deg - fan).abs() <= 0.1, "{travel} mm: {e:?}");
        }
        seen.push((travel, fan));
    }
    println!("the circle skirt dragged past what it takes: {seen:?}");
    let most = last;
    assert!(
        most < mou_core::MAX_FAN_DEG,
        "it stopped short of the end of the drag: {most}°"
    );
    assert!(
        seen.iter().rev().take(5).all(|s| s.1 == most),
        "it stays where it stopped: {seen:?}"
    );
    // One tenth more is refused: the drag stopped at the last that fits.
    let mut probe = circle_skirt_at(GOLDEN_SIZE);
    let edit_fan = |engine: &mut Engine, deg: f64, gesture: u32| {
        engine
            .apply_line_edit(
                Edit::SetHemFan {
                    curve: hem,
                    deg: Some(deg),
                },
                Some(GestureId(gesture)),
                mou_core::EditLabel::SetSpread,
            )
            .expect("a fan in range");
        settle(engine);
    };
    edit_fan(&mut probe, most + 0.1, 2);
    let refused = probe
        .scene()
        .pattern
        .view()
        .pieces
        .iter()
        .find_map(|p| match p.refused {
            Some(PatternRefusal::SpreadRefused { why, .. }) => Some(why),
            _ => None,
        });
    println!("the circle skirt at {most}° + 0.1°: {refused:?}");
    assert!(refused.is_some(), "{}° fits too", most + 0.1);
    table_pointer(&mut engine, PointerPhase::Up, at + 2400.0 * dir, target, 1);
    same_as_new(&mut engine, "the fan stopped at the last that fits");
}

/// A fan written in the document that no longer fits (here written by an edit) stays there,
/// refused with its reason; a drag from it goes back, never further (M3 review C, M1).
#[test]
fn a_fan_that_does_not_fit_stays_refused_with_its_reason() {
    let mut engine = circle_skirt_at(GOLDEN_SIZE);
    let (view, _) = table(&mut engine);
    let hem = hem_curve(&view);
    engine
        .apply_line_edit(
            Edit::SetHemFan {
                curve: hem,
                deg: Some(300.0),
            },
            Some(GestureId(3)),
            mou_core::EditLabel::SetSpread,
        )
        .expect("a fan in range");
    settle(&mut engine);
    let view = engine.scene().pattern.view();
    for p in &view.pieces {
        let Some(PatternRefusal::SpreadRefused { curve, why, .. }) = p.refused else {
            panic!("refused: {:?}", p.refused);
        };
        assert_eq!(curve, hem);
        println!("300° on the circle skirt: {why:?}");
        assert_ne!(why, mou_core::SpreadProblem::Hinge, "a skirt has a hinge");
    }
    let blocked = view.pages.as_ref().and_then(|p| p.blocked);
    assert!(
        blocked.is_none()
            || matches!(
                blocked,
                Some(mou_core::NotPrintable::SpreadRefused { curve, .. }) if curve == hem
            ),
        "{blocked:?}"
    );
    assert_eq!(fan_of(&engine, hem), Some(300.0), "the document keeps it");
}

/// M3 review C, M2: at 54 the front of the circle skirt has more fan closed (some 25.8°) than
/// a quarter of a circle asks of each piece. The drag catches the finger where the garment
/// truly turns by a quarter of a circle (the front closed at its own fan, the back opened to
/// the rest), and the table says so.
#[test]
#[allow(clippy::float_cmp)]
fn the_drag_catches_a_true_quarter_with_a_piece_already_open() {
    let mut engine = circle_skirt_at(54);
    let (view, _) = table(&mut engine);
    let hem = hem_curve(&view);
    let front = view.pieces[0].id;
    let target = PatternTarget::Spread {
        edge: EdgeKey {
            piece: front,
            curve: hem,
        },
        end: mou_core::EdgeEnd::Last,
    };
    let (at, dir) = spread_handle(&engine, front, hem);
    table_pointer(&mut engine, PointerPhase::Down, at, target, 1);
    let mut seen = Vec::new();
    for k in 0..=150 {
        let travel = -2.0 * f64::from(k);
        table_pointer(
            &mut engine,
            PointerPhase::Move,
            at + travel * dir,
            target,
            1,
        );
        let view = engine.scene().pattern.view();
        let wheel = view
            .pieces
            .iter()
            .flat_map(|p| &p.edges)
            .find(|e| e.hem && e.curve == hem)
            .map_or(f64::NAN, |e| e.wheel_deg);
        seen.push((travel, fan_of(&engine, hem), wheel, true_wheel(view, hem)));
    }
    println!("the circle skirt at 54 dragged in: {seen:?}");
    for s in &seen {
        if s.1.is_some() {
            assert!((s.2 - s.3).abs() <= 1e-9, "the table sums truly: {s:?}");
        }
    }
    let quarter: Vec<_> = seen
        .iter()
        .filter(|s| s.1.is_some_and(|f| (s.3 - 90.0).abs() <= 0.05 && f < 22.5))
        .collect();
    assert!(
        quarter.len() >= 2,
        "a true quarter catches the finger: {seen:?}"
    );
    let fan = quarter[0].1.expect("open");
    assert!(
        quarter.iter().all(|s| s.1 == Some(fan)),
        "one fan: {quarter:?}"
    );
    println!("a true quarter at 54: {fan}° of fan for the line");
    table_pointer(&mut engine, PointerPhase::Up, at, target, 1);
    same_as_new(&mut engine, "a true quarter at 54");
}

/// M3 review C, m1: a ratio out of range sent for a hem opened by a fan is refused before
/// anything is written: the fan stays, no undo step.
#[test]
#[allow(clippy::float_cmp)]
fn a_ratio_out_of_range_on_a_fan_leaves_the_document_as_it_was() {
    let mut engine = circle_skirt_at(GOLDEN_SIZE);
    let (view, _) = table(&mut engine);
    let hem = hem_curve(&view);
    let front = view.pieces[0].id;
    let fan = fan_of(&engine, hem);
    assert_eq!(fan, Some(45.0));
    let steps = engine.history().undo_steps();
    let entries = engine.history().undo_len();
    for ratio in [7.0, 0.5, f64::NAN] {
        edit(&mut engine, spread_edit(front, hem, Some(ratio)), 4);
        assert_eq!(fan_of(&engine, hem), fan, "×{ratio}: the fan stays");
        assert_eq!(ratio_of(&engine, front, hem), 1.0, "×{ratio}");
        assert_eq!(engine.history().undo_steps(), steps, "×{ratio}: no step");
        assert_eq!(engine.history().undo_len(), entries, "×{ratio}");
    }
}

// ---------------------------------------------------------------------------------------------
// The sequences of the ease twice (M3-T31): with the probe of `test-util`, a function of
// another shape that would show a mistake in the keys of the ease, and with the true ease of
// `mou_mesh::body::ease`, whose field waits for the end of a gesture (M3-d R2).

#[test]
fn an_ease_finishes_the_pieces_as_a_new_engine() {
    an_ease_finishes_the_pieces_as_a_new_engine_with(true);
}

#[test]
fn an_ease_finishes_the_pieces_as_a_new_engine_with_the_true_ease() {
    an_ease_finishes_the_pieces_as_a_new_engine_with(false);
}
