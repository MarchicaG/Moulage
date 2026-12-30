//! The closures the user chose, on the pattern (M8-T09, D163): how much of a seam stays open
//! on the pieces that carry it, where the sewing stops, the margin, what is written, and that
//! it takes the place of the opening the core finds by itself (D116).
//!
//! That a garment without closures keeps its bytes is in `pdf_bytes.rs`; that the two cut
//! edges beside a zip end together, in `seam_ends_golden.rs`.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use glam::DVec2;
use mou_core::scene::curves::path_point_anchor;
use mou_core::{
    Closure, ClosureEnd, ClosureFrom, ClosureKind, ClosureNote, ClosurePlace, ClosureProblem,
    ClosureView, Command, CurveId, CurveKind, EdgeKey, Edit, EditLabel, Engine, Event, GestureId,
    Mode, NodeId, Paper, PatternView, PieceId, PrintWarning, SewingStepKind, UiUpdate,
};
use mou_pattern::seams::SeamKind;
use proptest::prelude::*;

const FRONT: CurveId = CurveId::CENTRE_FRONT;
const BACK: CurveId = CurveId::CENTRE_BACK;

fn golden(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn open(json: String) -> Engine {
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

fn resize(engine: &mut Engine, size: u32) {
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    settle(engine);
}

fn load(name: &str, size: u32) -> Engine {
    let mut engine = open(golden(name));
    resize(&mut engine, size);
    engine
}

fn zip(from: ClosureFrom, mm: Option<f64>) -> Closure {
    Closure {
        from,
        mm,
        kind: ClosureKind::Zip,
    }
}

fn from_start(mm: f64) -> Closure {
    zip(ClosureFrom::Start, Some(mm))
}

fn set(engine: &mut Engine, curve: CurveId, closure: Option<Closure>) {
    engine.submit(Command::Edit {
        edit: Edit::SetClosure { curve, closure },
        gesture: None,
    });
    settle(engine);
}

fn view(engine: &Engine) -> &PatternView {
    engine.scene().pattern.view()
}

/// The closure along `curve` as the table shows it.
fn shown(engine: &Engine, curve: CurveId) -> ClosureView {
    *view(engine)
        .closures
        .iter()
        .find(|c| c.curve == curve)
        .unwrap_or_else(|| panic!("no closure along {curve:?}"))
}

/// The table, its geometry and its PDF on A0.
fn table(engine: &mut Engine) -> (PatternView, Vec<f32>, Vec<u8>) {
    settle(engine);
    let mut shown = view(engine).clone();
    shown.revision = 0;
    let geometry = engine.pattern_geometry().to_vec();
    (shown, geometry, print(engine, Vec::new()))
}

fn print(engine: &mut Engine, sizes: Vec<u32>) -> Vec<u8> {
    engine.submit(Command::ExportPdf {
        paper: Paper::A0,
        title: None,
        sizes: Box::new(sizes),
    });
    engine.process();
    let pdf = engine.take_export();
    assert!(pdf.starts_with(b"%PDF-"), "a PDF");
    pdf
}

/// The pages before the sheets, one or more.
fn cover(pdf: &[u8]) -> String {
    let pages = pdf_read::read(pdf).pages;
    let is_sheet = |t: &String| t.contains(" \u{B7} foglio ");
    let cover = pages.iter().take_while(|p| !p.texts.iter().any(is_sheet));
    let said: Vec<String> = cover.flat_map(|p| p.texts.clone()).collect();
    said.join(" ")
}

/// The length of the outline between two points on edge `edge` of `piece`, both on it, mm.
fn along(engine: &Engine, piece: PieceId, edge: u32, at: DVec2) -> [f64; 2] {
    let outline = engine.scene().pattern.opened(piece).expect("an outline");
    let points = outline.edge_points(edge as usize);
    let mut walked = 0.0;
    let mut best = (f64::MAX, 0.0);
    for w in points.windows(2) {
        let (span, len) = (w[1] - w[0], w[0].distance(w[1]));
        let t = ((at - w[0]).dot(span) / span.length_squared()).clamp(0.0, 1.0);
        let off = (w[0] + span * t).distance(at);
        if off < best.0 {
            best = (off, walked + len * t);
        }
        walked += len;
    }
    assert!(best.0 < 1e-6, "{at} is {} mm off the seam line", best.0);
    [best.1, walked - best.1]
}

/// The side of the one-shoulder dress, drawn whole, with no centre: 22 cm of zip open the same
/// length on both pieces, on a margin of 15 mm, and where they stop is marked on each.
#[test]
fn a_zip_down_the_side_of_the_one_shoulder_dress() {
    for size in [38, 44, 54] {
        let mut engine = load("abito-monospalla", size);
        let (side, below) = (CurveId(2), CurveId(14));
        set(&mut engine, side, Some(from_start(100.0)));
        let c = shown(&engine, side);
        assert_eq!((c.problem, c.note), (None, None), "{size}: {c:?}");
        assert_eq!(c.place, ClosurePlace::Line, "drawn on both sides");
        assert_eq!((c.label_cm, c.span_mm), (10, [0.0, 100.0]));
        assert_eq!(c.reaches, [true, false], "from the armhole");
        let marks: Vec<_> = view(&engine).closure_marks.clone();
        assert_eq!(marks.len(), 4, "two ends on two pieces");
        let scene = &engine.scene().pattern;
        let pieces: Vec<PieceId> = scene.seam_pieces().collect();
        let mut stops = Vec::new();
        for m in scene.closures().marks.iter().filter(|m| m.stop) {
            assert_eq!(m.end, ClosureEnd::To);
            let piece = pieces[m.piece as usize];
            // From one of the ends of the edge, plus the stretches of the side before it.
            let edge = scene
                .closures()
                .edges
                .iter()
                .find(|e| (e.piece, e.edge) == (m.piece, m.edge))
                .expect("an edge of the closure");
            let down = edge.chain_mm[0] < edge.chain_mm[1];
            let walked = along(&engine, piece, m.edge, m.at)[usize::from(!down)];
            let before = edge.chain_mm[0].min(edge.chain_mm[1]);
            assert!(
                (before + walked - 100.0).abs() < 0.1,
                "{size}: {before} + {walked} mm on {piece:?}"
            );
            stops.push(piece);
        }
        assert_eq!(stops.len(), 2, "{size}: {stops:?}");
        assert_ne!(stops[0], stops[1]);
        for e in &view(&engine).closure_edges {
            let piece = view(&engine).pieces.iter().find(|p| p.id == e.piece);
            let edge = &piece.expect("a piece").edges[e.edge as usize];
            assert_eq!((edge.curve, edge.allowance_mm), (side, 15.0));
        }

        // Down to the waist and on into the skirt: two lines that share a node, one zip.
        set(&mut engine, side, Some(zip(ClosureFrom::Start, None)));
        let alone = shown(&engine, side);
        assert!((alone.seam_mm - alone.span_mm[1] - 20.0).abs() < 1e-9);
        assert_eq!(alone.reaches, [true, false], "the waist stops it");
        let waist = engine.scene().pattern.seams().seams.iter();
        let skirts: Vec<_> = waist.filter(|s| [14, 15].contains(&s.curve)).collect();
        assert_eq!(skirts.len(), 2);
        let joined = [below, CurveId(15)].into_iter().find(|&skirt| {
            set(&mut engine, skirt, Some(from_start(150.0)));
            let ok = shown(&engine, skirt).reaches[0];
            if !ok {
                set(&mut engine, skirt, None);
            }
            ok
        });
        let skirt = joined.expect("one of the two sides of the skirt is under the zip");
        let (up, down) = (shown(&engine, side), shown(&engine, skirt));
        assert_eq!(up.span_mm, [0.0, up.seam_mm], "no stop at the waist");
        assert_eq!((up.reaches, down.reaches), ([true; 2], [true, false]));
        assert_eq!(up.group, down.group);
        assert_eq!(up.label_cm, down.label_cm);
        let total = up.seam_mm + 150.0;
        assert!(
            (total / 10.0 - f64::from(up.label_cm)).abs() <= 1.0,
            "{total}"
        );
        let sewing = &view(&engine).sewing;
        let zips = sewing.iter().filter(|s| s.kind == SewingStepKind::Zip);
        assert_eq!(zips.count(), 1, "one zip, one step: {sewing:?}");
    }
}

/// The centre front of the trousers: the automatic opening at the back goes, the words of the
/// cover follow the zip, which stops 20 mm above the crotch at the lowest.
#[test]
fn a_zip_down_the_front_of_the_trousers() {
    for size in [38, 44, 54] {
        let mut engine = load("pantaloni", size);
        assert!(engine.scene().pattern.openings()[0].back, "by itself");
        set(&mut engine, FRONT, Some(from_start(180.0)));
        let c = shown(&engine, FRONT);
        assert_eq!(c.place, ClosurePlace::CentreFront);
        assert_eq!((c.span_mm, c.label_cm), ([0.0, 180.0], 18), "{size}: {c:?}");
        assert_eq!(c.reaches, [true, false]);
        let openings = engine.scene().pattern.openings();
        assert_eq!(openings.len(), 1);
        assert!(!openings[0].back && !openings[0].whole);
        assert!((openings[0].total_mm - 180.0).abs() < 1e-9);
        let said = cover(&print(&mut engine, Vec::new()));
        assert!(
            said.contains("dal basso fino al cerchietto; sopra resta aperto per la cerniera"),
            "{size}: {said}"
        );
        assert!(!said.contains("centro dietro resta aperto"), "{said}");
        // The step of the zip is after the seam it is in, and before the hem if any.
        let steps = &view(&engine).sewing;
        let at = steps.iter().position(|s| s.kind == SewingStepKind::Zip);
        let at = at.expect("a step of its own");
        assert_eq!(steps[at - 1].kind, SewingStepKind::Close);
        assert_eq!(steps[at].closure, Some(0));

        // As low as it goes: 20 mm clear of the inside leg seam, on whichever piece it is.
        set(&mut engine, FRONT, Some(zip(ClosureFrom::Start, None)));
        let c = shown(&engine, FRONT);
        let table = engine.scene().pattern.seams();
        let first = table.seams.iter().find(|s| {
            let edges = &engine.scene().pattern.closures().edges;
            Some(s.label) == edges.first().map(|e| e.seam)
        });
        let fork = first.expect("the seam from the waist").len_mm[0];
        assert!(
            (fork - 20.0 - c.span_mm[1]).abs() < 1e-6,
            "{size}: {c:?}, {fork}"
        );
        assert_eq!(c.note, None, "no length was asked");
    }
}

/// Garments with the mirror on, or cut as a mirrored pair, have the side twice: one opens.
#[test]
fn on_a_side_that_is_there_twice_only_the_left_opens() {
    for (name, side) in [("gonna-guidata", 2), ("gonna", 4), ("pantaloni", 2)] {
        let mut engine = load(name, 44);
        let pieces = |e: &Engine| -> Vec<_> { view(e).pieces.iter().map(|p| p.copies).collect() };
        let before = pieces(&engine);
        set(&mut engine, CurveId(side), Some(from_start(150.0)));
        assert_eq!(shown(&engine, CurveId(side)).place, ClosurePlace::Left);
        assert_eq!(pieces(&engine), before, "cut as before");
        assert!(engine.scene().pattern.openings().is_empty(), "{name}");
    }
}

/// Voices of lines that are not there are ignored, those of lines that are not sewn say it, and D116
/// stays as it was.
#[test]
fn orphans_open_nothing() {
    for (name, curve, said) in [
        // The hem; a line that is not there; the front, on the fold.
        ("gonna-guidata", CurveId(1), true),
        ("gonna-guidata", CurveId(99), false),
        ("gonna-guidata", FRONT, true),
        // The mirror is off.
        ("abito-monospalla", BACK, false),
        ("gonna", BACK, false),
    ] {
        let mut doc: serde_json::Value = serde_json::from_str(&golden(name)).expect("json");
        let plain = table(&mut open(doc.to_string()));
        if doc["edges"].is_null() {
            doc["edges"] = serde_json::json!({});
        }
        doc["edges"]["closures"] =
            serde_json::json!([{"curve": curve.0, "from": "start", "mm": 200.0, "kind": "zip"}]);
        let mut engine = open(doc.to_string());
        assert_eq!(engine.document().edges.closures().curves(), [curve]);
        assert!(!engine.scene().pattern.closures().chosen());
        let mut now = table(&mut engine);
        let why: Vec<_> = now
            .0
            .closures
            .drain(..)
            .map(|c| (c.curve, c.problem))
            .collect();
        let unsewn = (curve, Some(ClosureProblem::Unsewn));
        assert_eq!(
            why,
            if said { vec![unsewn] } else { vec![] },
            "{name} {curve:?}"
        );
        assert!(now == plain, "{name} {curve:?}");
    }
    // A seam opened by the user after the zip was put in it.
    let mut engine = load("pantaloni", 44);
    set(&mut engine, FRONT, Some(from_start(180.0)));
    let front = view(&engine).closure_edges[0].piece;
    for piece in engine.scene().pattern.seam_pieces().collect::<Vec<_>>() {
        engine.submit(Command::Edit {
            edit: Edit::SetEdgeCentre {
                edge: EdgeKey {
                    piece,
                    curve: FRONT,
                },
                kind: Some(mou_core::CentreKind::Open),
            },
            gesture: None,
        });
    }
    settle(&mut engine);
    let why: Vec<_> = view(&engine).closures.iter().map(|c| c.problem).collect();
    assert_eq!(why, [Some(ClosureProblem::Unsewn)], "{front:?}");
}

/// No zip in a gathered seam: the reason is said, and the garment opens by itself as before.
#[test]
fn a_gathered_seam_takes_no_zip() {
    let mut engine = load("corpetto-manica", 44);
    let plain = table(&mut engine);
    let cap = CurveId(2);
    set(&mut engine, cap, Some(from_start(100.0)));
    let c = shown(&engine, cap);
    assert_eq!(c.problem, Some(ClosureProblem::Gathered));
    assert_eq!((c.label_cm, c.span_mm), (0, [0.0; 2]));
    assert_eq!(view(&engine).closure_edges, []);
    let (mut with, geometry, pdf) = table(&mut engine);
    with.closures.clear();
    assert!((with, geometry, pdf) == plain, "nothing else changes");
}

/// The side of the bodice is in two stretches, a dart arrives between them: a zip runs over
/// it, and does not stop within 20 mm of it.
#[test]
fn a_zip_over_a_dart_stops_clear_of_it() {
    let mut engine = load("corpetto", 44);
    let table = engine.scene().pattern.seams();
    let join = |c: u32| {
        table
            .seams
            .iter()
            .filter(move |s| s.curve == c && s.kind == SeamKind::Join)
    };
    let side = (0..20)
        .find(|&c| {
            let mut seams = join(c);
            let first = seams.next().map(|s| s.run);
            first.is_some() && seams.next().map(|s| s.run) == first && {
                // Not the shoulder: it is the longer.
                join(c).map(|s| s.len_mm[0]).sum::<f64>() > 150.0
            }
        })
        .expect("a side in two stretches");
    let dart = join(side).next().expect("the first stretch").len_mm;
    let dart = f64::midpoint(dart[0], dart[1]);
    let side = CurveId(side);
    assert!((40.0..90.0).contains(&dart), "{dart}");
    for (asked, span, note) in [
        (dart - 21.0, dart - 21.0, None),
        (dart - 19.0, dart - 20.0, Some(ClosureNote::Moved)),
        (dart + 19.0, dart - 20.0, Some(ClosureNote::Moved)),
        (dart + 21.0, dart + 21.0, None),
    ] {
        // Off the steps of a command, as a file can have it.
        let mut doc = engine.document().clone();
        doc.apply(&Edit::SetClosure {
            curve: side,
            closure: Some(from_start(asked)),
        })
        .expect("a closure");
        let engine = open(serde_json::to_string(&doc).expect("a document"));
        let c = shown(&engine, side);
        assert!((c.span_mm[1] - span).abs() < 1e-6, "{asked}: {c:?}");
        assert_eq!(c.note, note, "{asked}");
        let open_edges = view(&engine).closure_edges.iter();
        let count = open_edges.filter(|e| e.open_mm.is_some()).count();
        assert_eq!(count, if span > dart { 4 } else { 2 }, "{asked}");
    }
    // Every stretch of the side has the margin, open or not: no step where the dart is.
    set(&mut engine, side, Some(from_start(30.0)));
    let edges = &view(&engine).closure_edges;
    assert_eq!(edges.len(), 4);
}

/// A dart drawn as a V on the side: its mouth is one point once sewn, and the zip goes over it.
#[test]
fn a_zip_goes_over_a_dart_drawn_as_a_v() {
    let mut engine = load("gonna", 44);
    let side = CurveId(4);
    let plain = {
        set(&mut engine, side, Some(zip(ClosureFrom::Start, None)));
        shown(&engine, side).seam_mm
    };
    let scene = engine.scene();
    let topo = scene.body.topology();
    let path = &scene.curves.get(side).expect("the side").path().path.points;
    let on_side = |share: usize| path_point_anchor(topo, &path[path.len() * share / 10]);
    let mouth = [on_side(4), on_side(5)].map(|a| a.expect("on the body"));
    // The apex, on the front, 60 mm in from the middle of the mouth.
    let at = |a| {
        let p = scene.body.surface_point(a).expect("on the body");
        let surface = scene.body.surface();
        p.position(surface.topo, surface.pos).as_dvec3()
    };
    let middle = at(mouth[0]).midpoint(at(mouth[1]));
    let mesh = scene.pattern.mesh(PieceId(0)).expect("the front");
    let mut pos = Vec::new();
    mesh.positions(topo, scene.body.positions(), &mut pos);
    let apex = (0..pos.len())
        .filter(|&v| pos[v].distance(middle) > 60.0)
        .min_by(|&a, &b| {
            let off = |v: usize| pos[v].distance(middle) + (pos[v].y - middle.y).abs();
            off(a).total_cmp(&off(b))
        })
        .expect("a vertex");
    let apex = path_point_anchor(topo, &mesh.points[apex]).expect("on the body");
    let mut nodes: Vec<_> = engine
        .document()
        .lines
        .curve(side)
        .expect("the side")
        .nodes
        .to_vec();
    let edit = |engine: &mut Engine, edit| {
        engine
            .apply_line_edit(edit, None, EditLabel::DrawLine)
            .expect("an edit");
    };
    let mut ids = Vec::new();
    for at in [mouth[0], mouth[1], apex] {
        let id = engine.new_node_id().expect("ids left");
        edit(&mut engine, Edit::AddNode { id, at });
        ids.push(id);
    }
    // The nodes of the mouth on the side, by height.
    let height = |engine: &Engine, id| {
        let scene = engine.scene();
        let surface = scene.body.surface();
        let at = engine.document().lines.node(id).expect("a node");
        let p = scene.body.surface_point(at).expect("on the body");
        p.position(surface.topo, surface.pos).y
    };
    nodes.extend(&ids[..2]);
    nodes.sort_by(|&a, &b| height(&engine, b).total_cmp(&height(&engine, a)));
    edit(&mut engine, Edit::SetCurveNodes { id: side, nodes });
    for mouth in [ids[0], ids[1]] {
        let id = engine.new_curve_id().expect("ids left");
        let nodes = vec![mouth, ids[2]];
        let kind = CurveKind::Geodesic;
        edit(&mut engine, Edit::AddCurve { id, kind, nodes });
    }
    settle(&mut engine);
    let table = engine.scene().pattern.seams();
    let legs = table.legs_of(0).chain(table.legs_of(1)).count();
    assert_eq!(legs, 1, "the V is a dart");
    let c = shown(&engine, side);
    let stretches: f64 = table
        .seams
        .iter()
        .filter(|s| s.curve == side.0 && s.kind == SeamKind::Join)
        .map(|s| f64::midpoint(s.len_mm[0], s.len_mm[1]))
        .sum();
    assert_eq!(view(&engine).closure_edges.len(), 4, "both stretches");
    assert!((c.seam_mm - stretches).abs() < 1e-9, "{c:?} {stretches}");
    assert!(c.seam_mm < plain - 20.0, "the mouth is not sewn: {c:?}");
}

/// The waist of the dress goes round and closes: a zip as long as the line takes the skirt off,
/// a shorter one runs from its first node, one way or the other.
#[test]
fn a_zip_on_a_closed_line() {
    let mut engine = load("abito-monospalla", 44);
    let waist = CurveId(4);
    set(&mut engine, waist, Some(zip(ClosureFrom::Start, None)));
    let c = shown(&engine, waist);
    assert_eq!((c.span_mm, c.reaches), ([0.0, c.seam_mm], [true; 2]));
    assert!(view(&engine).closure_marks.iter().all(|m| !m.stop));
    let mut opened = Vec::new();
    for from in [ClosureFrom::Start, ClosureFrom::End] {
        set(&mut engine, waist, Some(zip(from, Some(100.0))));
        let c = shown(&engine, waist);
        assert_eq!((c.problem, c.reaches), (None, [false; 2]), "{c:?}");
        assert!((c.span_mm[1] - c.span_mm[0] - 100.0).abs() < 1e-9, "{c:?}");
        let edges = &view(&engine).closure_edges;
        opened.push(edges.iter().find(|e| e.open_mm.is_some()).map(|e| e.label));
    }
    assert_ne!(opened[0], opened[1], "from the same node, the other way");
}

/// An opening shorter than the zip asked by less than a millimetre: no note, and the zip keeps
/// its length in writing. By a millimetre or more it is said: down the side the seam is short,
/// down the front the end moves back from another seam.
#[test]
fn less_than_a_millimetre_is_not_short() {
    let side = CurveId(2);
    let doc: serde_json::Value = serde_json::from_str(&golden("pantaloni")).expect("json");
    let with = |curve: CurveId, mm: f64| {
        let mut doc = doc.clone();
        doc["edges"]["closures"] =
            serde_json::json!([{"curve": curve.0, "from": "start", "mm": mm, "kind": "zip"}]);
        shown(&open(doc.to_string()), curve)
    };
    for (curve, said) in [(side, ClosureNote::Short), (FRONT, ClosureNote::Moved)] {
        let most = match said {
            ClosureNote::Short => with(curve, 1e6).span_mm[1],
            // 20 mm before the seam that arrives first.
            ClosureNote::Moved => with(curve, 340.0).span_mm[1],
        };
        for (over, note) in [
            (0.0, None),
            (0.4, None),
            (0.99, None),
            (1.01, Some(said)),
            (1.5, Some(said)),
        ] {
            let c = with(curve, most + over);
            assert_eq!((c.problem, c.note), (None, note), "{over}: {c:?}");
            assert!((c.span_mm[1] - most).abs() < 1e-9, "{over}: {c:?}");
        }
    }

    // 20 cm down the side at the 44: 199.8 mm of seam.
    let mut engine = load("pantaloni", 44);
    set(&mut engine, side, Some(from_start(200.0)));
    let c = shown(&engine, side);
    assert!(c.span_mm[1] < 200.0 && c.span_mm[1] > 199.0, "{c:?}");
    assert_eq!((c.note, c.label_cm), (None, 20), "{c:?}");
}

/// A length no seam has, from a file; and the same zip at sizes that are too small for it: it
/// opens what there is, with a note, and stops nothing.
#[test]
fn a_seam_shorter_than_its_zip_is_said() {
    let mut doc: serde_json::Value = serde_json::from_str(&golden("pantaloni")).expect("json");
    doc["edges"]["closures"] =
        serde_json::json!([{"curve": FRONT.0, "from": "start", "mm": 1e308, "kind": "zip"}]);
    let mut engine = open(doc.to_string());
    let c = shown(&engine, FRONT);
    assert_eq!(c.note, Some(ClosureNote::Short));
    assert!(c.span_mm[1] < c.seam_mm && c.seam_mm < 1000.0, "{c:?}");
    print(&mut engine, Vec::new());

    // Between the shortest and the longest front of the nine sizes.
    let mut engine = load("pantaloni", 38);
    set(&mut engine, FRONT, Some(zip(ClosureFrom::Start, None)));
    let least = shown(&engine, FRONT).seam_mm - 20.0;
    resize(&mut engine, 54);
    let most = shown(&engine, FRONT).seam_mm - 20.0;
    assert!(most > least + 20.0, "{least} {most}");
    let asked = (f64::midpoint(least, most) / 10.0).round() * 10.0;
    set(&mut engine, FRONT, Some(from_start(asked)));
    assert_ne!(shown(&engine, FRONT).note, Some(ClosureNote::Short));
    engine.submit(Command::CheckSizes {});
    engine.process();
    settle(&mut engine);
    let checks = &engine.sizes_view().checks;
    assert_eq!(checks.len(), 9);
    assert!(checks[0].closure_short && !checks[8].closure_short);
    let turn = checks.iter().position(|c| !c.closure_short).expect("one");
    assert!(
        checks[turn..].iter().all(|c| !c.closure_short),
        "{checks:?}"
    );
    // A note: the export goes on and says it.
    let _ = engine.write_update_json();
    print(&mut engine, vec![38, 54]);
    let update: UiUpdate =
        serde_json::from_str(engine.write_update_json().expect("an update")).expect("json");
    let warnings = update.events.iter().find_map(|e| match e {
        Event::ExportReady { warnings, .. } => Some(warnings.clone()),
        _ => None,
    });
    let said = warnings.expect("a print").into_iter().any(|w| {
        matches!(w, PrintWarning::ClosureShort { curve, asked_mm, .. }
            if curve == FRONT && (asked_mm - asked).abs() < 1e-9)
    });
    assert!(said);
}

/// Nine sizes nested: a mark for each, each where the zip stops at its size.
#[test]
fn nested_sizes_have_a_mark_each() {
    let mut engine = load("pantaloni", 44);
    set(&mut engine, FRONT, Some(from_start(180.0)));
    let sizes = vec![38, 40, 42, 44, 46, 48, 50, 52, 54];
    let pdf = pdf_read::read(&print(&mut engine, sizes));
    let circles = pdf.pages[1..]
        .iter()
        .flat_map(|p| &p.paths)
        .filter(|p| p.curved);
    assert_eq!(circles.count(), 9);
}

/// The margin is that of the user where there is one, on that side alone.
#[test]
fn the_margin_of_the_user_stays() {
    let mut engine = load("gonna", 44);
    let curve = CurveId(4);
    let edge = |piece| EdgeKey {
        piece: PieceId(piece),
        curve,
    };
    engine.submit(Command::Edit {
        edit: Edit::SetEdgeAllowance {
            edge: edge(0),
            mm: Some(20.0),
        },
        gesture: None,
    });
    set(&mut engine, curve, Some(from_start(200.0)));
    let margins =
        |e: &Engine| [0, 1].map(|p| e.scene().pattern.allowance(edge(p), &e.document().edges));
    assert_eq!(margins(&engine), [20.0, 15.0]);
    set(&mut engine, curve, None);
    assert_eq!(margins(&engine), [20.0, 10.0]);
}

/// What can be done to a garment with zips.
#[derive(Clone, Debug)]
enum Step {
    Zip(usize, bool, Option<u32>),
    Off(usize),
    Size(u32),
    Undo,
    Redo,
    Mirror(bool),
    Margin(usize, u32),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        4 => (0..6usize, any::<bool>(), prop::option::of(1..60u32))
            .prop_map(|(c, end, cm)| Step::Zip(c, end, cm)),
        1 => (0..6usize).prop_map(Step::Off),
        2 => prop::sample::select(vec![38, 44, 50, 54]).prop_map(Step::Size),
        2 => Just(Step::Undo),
        1 => Just(Step::Redo),
        1 => any::<bool>().prop_map(Step::Mirror),
        1 => (0..6usize, 0..30u32).prop_map(|(c, mm)| Step::Margin(c, mm)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// Whatever was done, the table and the PDF are those of a new engine; and every closure
    /// that holds keeps to its rules.
    #[test]
    fn the_table_is_that_of_a_new_engine(
        name in prop::sample::select(vec!["pantaloni", "abito", "abito-monospalla", "corpetto-manica"]),
        steps in prop::collection::vec(step(), 1..7),
    ) {
        let mut engine = load(name, 44);
        let first = table(&mut engine);
        let done = engine.history().undo_len();
        let mut curves: Vec<u32> = engine.scene().pattern.seams().seams.iter()
            .filter(|s| s.kind == SeamKind::Join).map(|s| s.curve).collect();
        curves.sort_unstable();
        curves.dedup();
        let line = |c: usize| CurveId(curves[c % curves.len()]);
        for s in &steps {
            // Not past the garment as it was opened.
            if matches!(s, Step::Undo) && engine.history().undo_len() <= done {
                continue;
            }
            let edit = |edit| Command::Edit { edit, gesture: None };
            engine.submit(match *s {
                Step::Zip(c, end, cm) => edit(Edit::SetClosure {
                    curve: line(c),
                    closure: Some(zip(
                        if end { ClosureFrom::End } else { ClosureFrom::Start },
                        cm.map(|cm| f64::from(cm) * 10.0),
                    )),
                }),
                Step::Off(c) => edit(Edit::SetClosure { curve: line(c), closure: None }),
                Step::Size(size) => Command::ApplySize { size, gesture: GestureId(7) },
                Step::Undo => Command::Undo {},
                Step::Redo => Command::Redo {},
                Step::Mirror(on) => edit(Edit::SetSymmetry { on }),
                Step::Margin(c, mm) => edit(Edit::SetEdgeAllowance {
                    edge: EdgeKey { piece: PieceId(0), curve: line(c) },
                    mm: Some(f64::from(mm)),
                }),
            });
            engine.process();
        }
        let shown = {
            settle(&mut engine);
            view(&engine).clone()
        };
        for c in shown.closures.iter().filter(|c| c.problem.is_none()) {
            let [from, to] = c.span_mm;
            prop_assert!(0.0 <= from && from < to && to <= c.seam_mm + 1e-9, "{c:?}");
            prop_assert!(f64::from(c.label_cm) >= 1.0, "{c:?}");
            if let Some(asked) = c.asked_mm {
                prop_assert!(to - from <= asked + 40.0 + 1e-6, "{c:?}");
                if c.note.is_none() {
                    // Less than a millimetre is no difference to say (`CLOSURE_SHORT_MM`).
                    prop_assert!((to - from - asked).abs() < 1.0, "{c:?}");
                }
            }
        }
        // The same engine at the same document, only if the table can be printed.
        let json = serde_json::to_string(engine.document()).expect("json");
        let mut fresh = open(json);
        settle(&mut fresh);
        let mut other = view(&fresh).clone();
        other.revision = shown.revision;
        prop_assert!(shown == other, "{steps:?}");
        prop_assert!(engine.pattern_geometry() == fresh.pattern_geometry(), "{steps:?}");

        // And back to where it was.
        while engine.history().undo_len() > done {
            engine.submit(Command::Undo {});
            engine.process();
        }
        prop_assert!(first.0.closures.is_empty());
        prop_assert!(table(&mut engine) == first, "{steps:?}");
    }
}

/// A line of the user along the centre back, on the same seam: one zip there, not two.
#[test]
fn two_closures_on_one_seam() {
    let mut engine = load("gonna-guidata", 44);
    let scene = engine.scene();
    let topo = scene.body.topology();
    let back = &scene.mirror.centre_paths()[1].points;
    let seam = scene.pattern.seams().seams.iter().find(|s| s.sides[1].twin);
    let mesh = {
        let k = seam.expect("the back").sides[0].piece as usize;
        let id = scene.pattern.seam_pieces().nth(k).expect("a piece");
        scene.pattern.mesh(id).expect("the back")
    };
    // A node on every vertex of the ring: the line runs on the ring itself.
    let on: Vec<_> = back.iter().filter(|p| mesh.points.contains(p)).collect();
    let nodes = on[3..on.len() - 3]
        .iter()
        .map(|p| path_point_anchor(topo, p).expect("on the body"));
    let nodes: Vec<_> = nodes.collect();
    let mut edit = |edit| {
        engine
            .apply_line_edit(edit, None, EditLabel::DrawLine)
            .expect("an edit");
    };
    let ids: Vec<NodeId> = (900..).map(NodeId).take(nodes.len()).collect();
    for (&id, &at) in ids.iter().zip(&nodes) {
        edit(Edit::AddNode { id, at });
    }
    let line = CurveId(90);
    edit(Edit::AddCurve {
        id: line,
        kind: CurveKind::Geodesic,
        nodes: ids,
    });
    settle(&mut engine);

    let seam_mm = |e: &Engine, c| shown(e, c).seam_mm;
    set(&mut engine, BACK, Some(from_start(150.0)));
    let whole = seam_mm(&engine, BACK);
    assert_eq!(
        shown(&engine, BACK).label_cm,
        15,
        "over the end of the line"
    );
    set(&mut engine, line, Some(zip(ClosureFrom::End, None)));
    let own = shown(&engine, line);
    assert!(own.seam_mm > 50.0 && own.seam_mm < whole - 10.0, "{own:?}");
    assert_eq!((own.problem, own.place), (None, ClosurePlace::CentreBack));
    let centre = shown(&engine, BACK);
    assert_eq!(centre.problem, Some(ClosureProblem::Taken));
    // The line goes, the closure of the centre comes back.
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(shown(&engine, BACK).problem, None);
}
