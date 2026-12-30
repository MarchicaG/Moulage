//! A line drawn across a piece leaves two pieces, each with what was on it: the trial of a beginner
//! lost the bodice of a dress when its waist was drawn.

#[path = "common/fly.rs"]
#[allow(dead_code)]
mod common;
#[allow(clippy::duplicate_mod)]
#[path = "common/lines.rs"]
mod lines;

use common::{edit, load, settle, view};
use mou_core::{
    CentreKind, Closure, ClosureFrom, ClosureKind, Command, CurveId, CurveKind, EdgeKey, Edit,
    EditLabel, Engine, GestureId, Measurement, Mode, NodeId, PieceId, PieceStatus, RefLineKey,
};

/// The bodice drawn on half the body: its hem at the waist, line by line as in its file.
const BODICE: &str = "corpetto";
const BACK: CurveId = CurveId::CENTRE_BACK;

fn pieces(engine: &Engine) -> Vec<(PieceId, u32)> {
    let mut out = Vec::new();
    for p in &engine.pieces_view().pieces {
        assert_eq!(p.status, PieceStatus::Ok, "{:?}", p.id);
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        out.push((p.id, (p.area_mm2 / 100.0).round() as u32));
    }
    assert_eq!(out.len(), view(engine).pieces.len(), "all on the table");
    out
}

fn ids(engine: &Engine) -> Vec<PieceId> {
    engine.document().pieces.ids().to_vec()
}

fn trace(engine: &mut Engine, line: RefLineKey) {
    engine.submit(Command::TraceReference { line });
    settle(engine);
}

fn undo(engine: &mut Engine) {
    engine.submit(Command::Undo {});
    settle(engine);
}

/// No area of the garment is lost: what the pieces were they still are together.
#[test]
fn a_line_across_the_pieces_loses_none_of_them() {
    for (name, line, more) in [
        (BODICE, RefLineKey::Bust, 3),
        ("abito", RefLineKey::Bust, 3),
        ("pantaloni", RefLineKey::Hips, 2),
        ("abito-monospalla", RefLineKey::Bust, 4),
    ] {
        let mut engine = load(name, 44);
        let before = pieces(&engine);
        let area = |of: &[(PieceId, u32)]| of.iter().map(|p| f64::from(p.1)).sum::<f64>();
        let steps = engine.history().undo_steps();
        let doc = engine.document().clone();
        trace(&mut engine, line);
        let after = pieces(&engine);
        assert_eq!(after.len(), before.len() + more, "{name}: {after:?}");
        let (was, is) = (area(&before), area(&after));
        assert!((was - is).abs() < 0.02 * was, "{name}: {was} {is}");
        // One step, both ways.
        assert_eq!(engine.history().undo_steps(), steps + 1);
        let divided = engine.document().clone();
        undo(&mut engine);
        assert_eq!(*engine.document(), doc, "{name}");
        engine.submit(Command::Redo {});
        settle(&mut engine);
        assert_eq!(*engine.document(), divided, "{name}");
        assert!(engine.history().verify(engine.document()));
    }
}

/// A piece smaller than this is a scrap, cm².
const SCRAP_CM2: u32 = 40;

/// The lines round every piece, from the same one however the piece is stored.
fn borders(engine: &Engine) -> Vec<(PieceId, Vec<String>)> {
    let of = |p: &mou_core::PatternPieceView| {
        let edges = p
            .edges
            .iter()
            .map(|e| format!("{} {:?}", e.curve.0, e.kind));
        let mut edges: Vec<String> = edges.collect();
        let turns = (0..edges.len()).map(|k| {
            let mut turned = edges.clone();
            turned.rotate_left(k);
            turned
        });
        edges = turns.min().unwrap_or_default();
        (p.id, edges)
    };
    view(engine).pieces.iter().map(of).collect()
}

/// Traces `line` and looks at the garment at every size: the same pieces, none a scrap that was not
/// there before, and no area lost.
fn no_scraps(engine: &mut Engine, line: RefLineKey, what: &str) {
    let at = |engine: &mut Engine, size: u32| {
        let gesture = GestureId(100 + size);
        engine.submit(Command::ApplySize { size, gesture });
        settle(engine);
    };
    let traced = 44;
    at(engine, traced);
    let lines = engine.document().lines.curve_count();
    trace(engine, line);
    if engine.document().lines.curve_count() == lines {
        return; // refused: the garment has that line
    }
    undo(engine);
    let mut before = Vec::new();
    for size in common::SIZES {
        at(engine, size);
        before.push(pieces(engine));
    }
    at(engine, traced);
    trace(engine, line);
    let made = borders(engine);
    for (size, before) in common::SIZES.into_iter().zip(before) {
        at(engine, size);
        let after = pieces(engine);
        for &(id, cm2) in &after {
            let old = before.iter().any(|&(b, _)| b == id);
            assert!(
                old || cm2 >= SCRAP_CM2,
                "{what} {line:?} {size}: {id:?} {cm2} cm²"
            );
        }
        let area = |of: &[(PieceId, u32)]| of.iter().map(|p| p.1).sum::<u32>();
        let lost = area(&before).abs_diff(area(&after));
        assert!(lost <= 8, "{what} {line:?} {size}: {lost} cm² lost");
        assert_eq!(borders(engine), made, "{what} {line:?} {size}");
    }
}

const LEVEL: [RefLineKey; 4] = [
    RefLineKey::Bust,
    RefLineKey::Underbust,
    RefLineKey::Waist,
    RefLineKey::Hips,
];

/// Traced beside the point of the side dart, the bust cut a scrap of 14 cm² off the bodice.
#[test]
fn a_line_traced_on_a_golden_garment_makes_no_scrap() {
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let mut names: Vec<String> = std::fs::read_dir(golden)
        .expect("the golden garments")
        .map(|entry| entry.expect("an entry"))
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().into_string().expect("a name"))
        .collect();
    names.sort();
    assert!(names.len() >= 18, "{names:?}");
    for name in names {
        for line in LEVEL {
            no_scraps(&mut load(&name, 44), line, &name);
        }
    }
}

/// The point of a dart just short of the bust, on it, or past it: the line passes clear of it. One
/// that comes to the bust squarely and ends on it is a seam then, as at every size.
#[test]
fn a_line_passes_clear_of_the_point_of_a_dart() {
    // The waist dart of the front, and the side dart, which the bust is refused along when its
    // point is up there.
    for (dart, past) in [
        (7, -4.0_f32),
        (7, -2.0),
        (7, -0.7),
        (7, 0.0),
        (7, 0.7),
        (7, 2.0),
        (7, 4.0),
        (8, -4.0),
        (8, -2.0),
        (8, 0.0),
    ] {
        let mut engine = load(BODICE, 44);
        let lines = &engine.document().lines;
        let tip = lines.curve(CurveId(dart)).and_then(|c| c.nodes.last());
        let id = *tip.expect("the point of the dart");
        let body = &engine.scene().body;
        let (topo, pos) = (body.topology(), body.positions());
        let at = lines.node(id).and_then(|at| body.surface_point(at));
        let at = at.expect("on the body").position(topo, pos);
        let bust = body.ref_line(RefLineKey::Bust).points.iter().copied();
        let mut to = bust
            .min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
            .expect("the bust");
        to.y += past;
        let hit = body
            .bvh()
            .closest_point(topo, pos, to, f32::INFINITY, |_| true);
        let point = hit.expect("the body").point;
        let at = mou_core::Anchor {
            face: point.face.0,
            u: point.uv[0],
            v: point.uv[1],
        };
        edit(&mut engine, Edit::MoveNode { id, at });
        no_scraps(
            &mut engine,
            RefLineKey::Bust,
            &format!("dart {dart} {past}"),
        );
        assert!(pieces(&engine).len() >= 5, "divided");
    }
}

/// Each half has what the piece had along the lines round it, and what is set by line is on the half
/// the line is of.
#[test]
fn each_half_keeps_what_was_on_it() {
    let mut engine = load("abito", 44);
    let view_of = |engine: &Engine, id: PieceId| {
        let mut all = view(engine).pieces.iter();
        all.find(|p| p.id == id).expect("on the table").clone()
    };
    // The back of the bodice, sewn at the centre, with a wide margin there, and a zip down all of it.
    let back = PieceId(1);
    let edge = EdgeKey {
        piece: back,
        curve: BACK,
    };
    let sewn = engine.document().edges.centre(edge);
    assert_eq!(sewn, Some(CentreKind::Seam));
    let mm = Some(25.0);
    edit(&mut engine, Edit::SetEdgeAllowance { edge, mm });
    let closure = Some(Closure {
        from: ClosureFrom::Start,
        mm: None,
        kind: ClosureKind::Zip,
    });
    let curve = BACK;
    edit(&mut engine, Edit::SetClosure { curve, closure });
    let zip = view(&engine).closures[0];
    assert_eq!(zip.problem, None);
    let before = ids(&engine);
    trace(&mut engine, RefLineKey::Bust);
    let halves: Vec<PieceId> = (view(&engine).pieces.iter())
        .filter(|p| p.edges.iter().any(|e| e.curve == BACK))
        .map(|p| p.id)
        .filter(|&id| id != PieceId(3))
        .collect();
    assert_eq!(halves.len(), 2, "{halves:?}");
    assert!(halves.contains(&back) && halves.iter().any(|id| !before.contains(id)));
    let after = view(&engine).closures[0];
    assert_eq!((after.problem, after.label_cm), (None, zip.label_cm));
    for &id in &halves {
        let own = view_of(&engine, id);
        let edge = own.edges.iter().find(|e| e.curve == BACK).expect("it");
        assert!((edge.allowance_mm - 25.0).abs() < 1e-9, "{id:?}");
        let key = EdgeKey {
            piece: id,
            curve: BACK,
        };
        assert_eq!(engine.document().edges.centre(key), Some(CentreKind::Seam));
        let opened = view(&engine).closure_edges.iter();
        assert!(opened.clone().any(|e| e.piece == id && e.open_mm.is_some()));
    }
}

/// While the line is drawn nothing is made; when the gesture ends, in its step.
#[test]
fn nothing_is_made_before_the_line_is_done() {
    let mut engine = load(BODICE, 44);
    let mut other = load(BODICE, 44);
    trace(&mut other, RefLineKey::Bust);
    let line = other.document().lines.curves().last().expect("the bust");
    let nodes: Vec<NodeId> = line.nodes.to_vec();
    let gesture = GestureId(77);
    let before = ids(&engine);
    // A closed line: its first node is its last too.
    for &id in &nodes[1..] {
        let at = other.document().lines.node(id).expect("a node");
        let edit = Edit::AddNode { id, at };
        engine
            .apply_line_edit(edit, Some(gesture), EditLabel::DrawLine)
            .expect("a node");
    }
    let (id, kind) = (line.id, CurveKind::Spline);
    let edit = Edit::AddCurve { id, kind, nodes };
    engine
        .apply_line_edit(edit, Some(gesture), EditLabel::DrawLine)
        .expect("a line");
    settle(&mut engine);
    assert_eq!(ids(&engine), before);
    engine.submit(Command::EndGesture { gesture });
    settle(&mut engine);
    assert_eq!(engine.document().pieces, other.document().pieces);
}

/// A garment saved without one of its halves opens as it was, and an undo gives no more than there was.
#[test]
fn only_a_line_makes_pieces() {
    let mut engine = load(BODICE, 44);
    let before = ids(&engine);
    trace(&mut engine, RefLineKey::Bust);
    let new: Vec<PieceId> = (ids(&engine).into_iter())
        .filter(|id| !before.contains(id))
        .collect();
    for id in new {
        let edit = Edit::RemovePiece { id };
        engine
            .apply_line_edit(edit, None, EditLabel::RemovePiece)
            .expect("it is there");
        settle(&mut engine);
    }
    assert_eq!(ids(&engine), before);
    engine.submit(Command::SaveDocument {});
    settle(&mut engine);
    let json = engine.take_document();
    let doc = engine.document().clone();

    // The line moved: it gives and takes, and cuts nothing off.
    let line = engine.document().lines.curves().last().expect("the bust");
    let (id, other) = (line.nodes[1], line.nodes[2]);
    let at = engine.document().lines.node(other).expect("a node");
    let hip = lines::line_at(&engine, RefLineKey::Waist, 0.1);
    for at in [at, hip] {
        let edit = Edit::MoveNode { id, at };
        if engine
            .apply_line_edit(edit, None, EditLabel::MoveNode)
            .is_ok()
        {
            settle(&mut engine);
            assert_eq!(ids(&engine), before);
            undo(&mut engine);
        }
    }

    let mut again = Engine::new();
    again.submit(Command::LoadDocument { json });
    again.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut again);
    assert_eq!(*again.document(), doc);
    let size = 50;
    let gesture = GestureId(5);
    again.submit(Command::ApplySize { size, gesture });
    settle(&mut again);
    assert_eq!(again.document().pieces, doc.pieces);
}

/// The wedge of a dart drawn as a V is no piece: its legs are sewn to each other.
#[test]
fn a_dart_drawn_as_a_v_stays_a_dart() {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: include_str!("data/v_waist_bodice.json").to_owned(),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    let before = ids(&engine);
    for one in [false, true] {
        let legs = [CurveId(7), CurveId(8)];
        let nodes = legs.map(|id| {
            let line = engine.document().lines.curve(id).expect("a leg");
            line.nodes.to_vec()
        });
        for id in legs {
            let edit = Edit::RemoveCurve { id };
            engine
                .apply_line_edit(edit, None, EditLabel::DeleteLine)
                .expect("a leg");
        }
        settle(&mut engine);
        let one_line = vec![nodes[0][0], nodes[0][1], nodes[1][0]];
        let drawn = if one { vec![one_line] } else { nodes.to_vec() };
        for nodes in drawn {
            let id = engine.new_curve_id().expect("ids left");
            let kind = CurveKind::Geodesic;
            engine
                .apply_line_edit(
                    Edit::AddCurve { id, kind, nodes },
                    None,
                    EditLabel::DrawLine,
                )
                .expect("a leg");
            settle(&mut engine);
        }
        assert_eq!(ids(&engine), before, "with one line: {one}");
        // As the file has it, for the other way.
        while engine.history().undo_steps() > 1 {
            undo(&mut engine);
        }
    }
}

/// Bust and hips on half a body, with the mirror and no seam at the side: one piece, from centre to
/// centre.
fn tube() -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    assert!(engine.document().symmetry);
    trace(&mut engine, RefLineKey::Bust);
    trace(&mut engine, RefLineKey::Hips);
    let seed = lines::line_at(&engine, RefLineKey::Waist, 0.13);
    let id = engine.new_piece_id().expect("ids left");
    let name = Box::default();
    let edit = Edit::AddPiece { id, seed, name };
    engine
        .apply_line_edit(edit, None, EditLabel::AddPiece)
        .expect("on the body");
    settle(&mut engine);
    engine
}

/// The walk of the trial: what goes from centre to centre is a half, with one line round it too.
#[test]
fn a_waist_without_a_side_seam_leaves_two_pieces() {
    let mut engine = tube();
    let whole = pieces(&engine);
    assert_eq!(whole.len(), 1);
    trace(&mut engine, RefLineKey::Waist);
    let halves = pieces(&engine);
    assert_eq!(halves.len(), 2, "{whole:?} {halves:?}");
    let area = halves.iter().map(|p| p.1).sum::<u32>();
    assert!(area.abs_diff(whole[0].1) < 20, "{whole:?} {halves:?}");
}

/// The pieces a line made go with it, in the step that takes it away; those of the user stay.
#[test]
fn a_line_taken_away_takes_its_pieces() {
    for (name, line) in [
        (BODICE, RefLineKey::Bust),
        ("abito", RefLineKey::Bust),
        ("pantaloni", RefLineKey::Hips),
    ] {
        let mut engine = load(name, 44);
        let doc = engine.document().clone();
        trace(&mut engine, line);
        let divided = engine.document().clone();
        assert!(divided.pieces.len() > doc.pieces.len());
        let last = divided.lines.curves().last().expect("it");
        let (id, first) = (last.id, last.nodes[1]);
        let steps = engine.history().undo_steps();
        engine.submit(Command::SetMode { mode: Mode::Lines });
        engine.submit(Command::SelectCurve { id });
        let gesture = GestureId(31);
        engine.submit(Command::DeleteSelection { gesture });
        settle(&mut engine);
        assert_eq!(engine.document().lines.curve(id), None, "{name}");
        assert_eq!(engine.document().pieces, doc.pieces, "{name}");
        assert_eq!(engine.document().edges, doc.edges, "{name}");
        assert_eq!(engine.history().undo_steps(), steps + 1);
        undo(&mut engine);
        assert_eq!(*engine.document(), divided, "{name}");

        // Drawn again and one of its pieces given a name: that one is the user's.
        let own = *divided.pieces.ids().last().expect("a half");
        let name = "Yoke".into();
        edit(&mut engine, Edit::SetPieceName { id: own, name });
        engine
            .apply_line_edit(Edit::RemoveCurve { id }, None, EditLabel::DeleteLine)
            .expect("a line");
        settle(&mut engine);
        assert_eq!(engine.document().pieces.len(), doc.pieces.len() + 1);
        assert!(engine.document().pieces.get(own).is_some());
        undo(&mut engine);
        assert!(engine.document().lines.node(first).is_some());
    }
}

/// A line on the front of [`tube`] through points at (height over `of`, angle round the body).
fn drawn(
    engine: &mut Engine,
    kind: CurveKind,
    through: &[(RefLineKey, f32, f32)],
) -> (CurveId, Vec<NodeId>) {
    let at = |&(of, over, angle): &(RefLineKey, f32, f32)| {
        lines::torso_point(engine, lines::line_height(engine, of) + over, angle)
    };
    let points: Vec<_> = through.iter().map(at).collect();
    let line = lines::add_curve(engine, kind, &points, false);
    settle(engine);
    line
}

/// A node dragged until the line no longer crosses: the same, at the end of the drag.
#[test]
fn a_line_that_stops_crossing_takes_its_pieces() {
    let mut engine = tube();
    let doc = engine.document().clone();
    let (top, low) = (
        (RefLineKey::Bust, 20.0, 90.0),
        (RefLineKey::Hips, -20.0, 90.0),
    );
    let (_, nodes) = drawn(&mut engine, CurveKind::Geodesic, &[top, low]);
    assert_eq!(pieces(&engine).len(), 2);
    let steps = engine.history().undo_steps();
    let up = lines::line_height(&engine, RefLineKey::Hips) + 40.0;
    let at = lines::torso_point(&engine, up, 90.0);
    lines::move_node(&mut engine, nodes[1], at, 41);
    settle(&mut engine);
    let gesture = GestureId(41);
    engine.submit(Command::EndGesture { gesture });
    settle(&mut engine);
    assert_eq!(engine.document().pieces, doc.pieces);
    assert_eq!(engine.history().undo_steps(), steps + 1);
    pieces(&engine);
}

/// Soft or straight: the line that begins to cross that way divides too, and back.
#[test]
fn a_line_made_soft_divides_too() {
    let mut engine = tube();
    let before = ids(&engine);
    let through = [
        (RefLineKey::Bust, 20.0, 50.0),
        (RefLineKey::Hips, 8.0, 70.0),
        (RefLineKey::Hips, 8.0, 110.0),
        (RefLineKey::Bust, 20.0, 130.0),
    ];
    let (id, _) = drawn(&mut engine, CurveKind::Geodesic, &through);
    assert_eq!(ids(&engine), before, "a notch");
    let steps = engine.history().undo_steps();
    for (kind, divided) in [(CurveKind::Spline, true), (CurveKind::Geodesic, false)] {
        let edit = Edit::SetCurveKind { id, kind };
        let gesture = Some(GestureId(51));
        engine.submit(Command::Edit { edit, gesture });
        settle(&mut engine);
        assert_eq!(ids(&engine).len() > before.len(), divided, "{kind:?}");
        pieces(&engine);
    }
    assert_eq!(engine.history().undo_steps(), steps + 2);
}

fn reopened(engine: &mut Engine) -> Engine {
    let json = engine.take_document();
    let mut again = Engine::new();
    again.submit(Command::LoadDocument { json });
    again.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut again);
    again
}

/// A save, a measure, an undo queued right behind the line find its pieces made.
#[test]
fn what_comes_in_the_frame_of_the_line_finds_its_pieces() {
    let mut done = load(BODICE, 44);
    let doc = done.document().clone();
    trace(&mut done, RefLineKey::Bust);
    let line = RefLineKey::Bust;

    let mut engine = load(BODICE, 44);
    engine.submit(Command::TraceReference { line });
    engine.submit(Command::SaveDocument {});
    settle(&mut engine);
    assert_eq!(engine.document(), done.document());
    assert_eq!(reopened(&mut engine).document(), done.document());

    let mut engine = load(BODICE, 44);
    let steps = engine.history().undo_steps();
    engine.submit(Command::TraceReference { line });
    let gesture = None;
    let (key, value_mm) = (Measurement::Bust, 930.0);
    let edit = Edit::SetMeasurement { key, value_mm };
    engine.submit(Command::Edit { edit, gesture });
    settle(&mut engine);
    assert_eq!(engine.document().pieces, done.document().pieces);
    assert_eq!(engine.history().undo_steps(), steps + 2);
    pieces(&engine);

    let mut engine = load(BODICE, 44);
    engine.submit(Command::TraceReference { line });
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(*engine.document(), doc);
    engine.submit(Command::Redo {});
    settle(&mut engine);
    assert_eq!(engine.document(), done.document());
}
