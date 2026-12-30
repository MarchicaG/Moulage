//! A row of buttons that is refused leaves the waistband of an open centre (M8,
//! `docs/plans/M8-bottoni.md`): 30 mm more at one end, with a button and a buttonhole of its own,
//! on the table, in the PDF and as worn. That the bands read no refused lap, whatever the reason,
//! is `scene::pattern::laps::tests`.
#![allow(clippy::float_cmp)] // values that are the same or are not

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use glam::Vec3A;
use mou_core::scene::{DrapeInput, DrapeScene, DrapeStatus};
use mou_core::{
    CentreKind, Command, CurveId, EdgeKey, Edit, EditLabel, Engine, GestureId, LapProblem, Mode,
    NodeId, Paper, PieceId,
};
use mou_math::Ray;
use mou_pattern::band::BAND_OVERLAP_MM;

const WAIST: CurveId = CurveId(0);
const FRONT: CurveId = CurveId::CENTRE_FRONT;
const BACK: CurveId = CurveId::CENTRE_BACK;

fn run(engine: &mut Engine, command: Command) {
    engine.submit(command);
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn edit(engine: &mut Engine, edit: Edit) {
    let gesture = None;
    run(engine, Command::Edit { edit, gesture });
}

fn buttons(engine: &mut Engine, curve: CurveId, mm: Option<u8>, gesture: u32) {
    let gesture = GestureId(gesture);
    run(engine, Command::SetButtons { curve, mm, gesture });
}

/// The garment with a waistband.
fn banded(name: &str) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    run(&mut engine, Command::LoadDocument { json });
    let mode = Mode::Pattern;
    run(&mut engine, Command::SetMode { mode });
    let (curve, mm) = (WAIST, Some(40.0));
    edit(&mut engine, Edit::SetBand { curve, mm });
    engine
}

/// Moves each of `nodes` to where the ray that `to` makes of its place meets the body.
fn move_nodes(engine: &mut Engine, nodes: &[NodeId], to: impl Fn(Vec3A) -> Ray) {
    for &id in nodes {
        let body = &engine.scene().body;
        let surface = body.surface();
        let node = engine.document().lines.node(id).expect("a node");
        let point = body.surface_point(node).expect("on the body");
        let ray = to(point.position(surface.topo, surface.pos));
        let hit = body.raycast(&ray, f32::INFINITY);
        let at = mou_core::scene::anchor(hit.expect("the body").point);
        let moved = engine.apply_line_edit(Edit::MoveNode { id, at }, None, EditLabel::MoveNode);
        moved.expect("a node of the line");
    }
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

/// The back dart of the skirt next to its centre.
fn dart_near_the_centre(engine: &mut Engine) {
    move_nodes(engine, &[15, 14, 6, 49].map(NodeId), |p| {
        let way = Vec3A::Z * -p.z.signum();
        Ray::new(Vec3A::new(0.15 * p.x, p.y, 0.0) - 1000.0 * way, way)
    });
}

/// The bodice, on the fold at the back, with its neckline down to 75 mm above its hem in front.
fn deep_neckline() -> Engine {
    let mut engine = banded("corpetto-piega");
    let (edge, kind) = (
        EdgeKey {
            piece: PieceId(1),
            curve: BACK,
        },
        Some(CentreKind::Fold),
    );
    edit(&mut engine, Edit::SetEdgeCentre { edge, kind });
    for (id, x, y) in [(12, 25.0, 1220.0), (0, 0.0, 1102.0)] {
        move_nodes(&mut engine, &[NodeId(id)], |_| {
            Ray::new(Vec3A::new(x, y, 1000.0), -Vec3A::Z)
        });
    }
    engine
}

/// The band as worn: where its columns start and end, mm along it, the button and which end is
/// above.
fn worn(engine: &Engine) -> ([f32; 2], [f32; 2]) {
    let mut scene = DrapeScene::new();
    scene.update(&DrapeInput {
        body: &engine.scene().body,
        pattern: &engine.scene().pattern,
        on: true,
        curves_done: true,
        clock: None,
        hold: false,
    });
    assert_eq!(scene.status(), DrapeStatus::Ready);
    let [head] = scene.bands().heads[..] else {
        panic!("{:?}", scene.bands().heads);
    };
    let columns = &scene.bands().columns;
    let ends = [head.first as usize, columns.len() - 2].map(|k| columns[k].along);
    (ends, [head.button, head.open])
}

/// What the PDF says, on A0, where no word is on two sheets.
fn print(engine: &mut Engine) -> String {
    engine.submit(Command::ExportPdf {
        paper: Paper::A0,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let pdf = engine.take_export();
    let why = engine.write_update_json().unwrap_or_default();
    assert!(pdf.starts_with(b"%PDF-"), "no PDF: {why}");
    let pages = pdf_read::read(&pdf).pages;
    let words: Vec<String> = pages.iter().flat_map(|p| p.texts.clone()).collect();
    words.join(" ")
}

/// The only band of `engine` is that of an open centre.
fn is_of_an_opening(engine: &mut Engine, what: &str) {
    let [band] = engine.scene().pattern.bands().bands() else {
        panic!("{what}: one band");
    };
    assert_eq!(band.problem, None, "{what}");
    let piece = &band.piece;
    assert_eq!(
        (piece.lap_mm, piece.overlap_mm),
        (0.0, BAND_OVERLAP_MM),
        "{what}"
    );
    let total: f64 = piece.parts.iter().map(|p| p.len_mm).sum();
    assert!(
        (total - piece.ring_mm - BAND_OVERLAP_MM).abs() < 1e-6,
        "{what}"
    );
    let ring_mm = piece.ring_mm;
    let view = &engine.scene().pattern.view().bands[0];
    assert_eq!(view.overlap_mm, BAND_OVERLAP_MM, "{what}");

    let ([start, end], [button, open]) = worn(engine);
    // The garment starts at the end of the band, which goes on past it by the whole overlap.
    let past = f64::from(end) - ring_mm;
    assert!(
        start == 0.0 && (BAND_OVERLAP_MM - 0.01..BAND_OVERLAP_MM + 20.0).contains(&past),
        "{what}: from {start}, {past} past the end"
    );
    assert!(button > 0.0 && open == 1.0, "{what}: {button} {open}");

    let said = print(engine);
    for words in ["la sormonta va sotto", "ormonta 3 cm"] {
        assert!(said.contains(words), "{what}: no {words:?} in {said}");
    }
    for wrong in [
        "A ogni estremit\u{E0} i",
        "anche sul cinturino",
        "quello del cinturino",
    ] {
        assert!(!said.contains(wrong), "{what}: {wrong:?} in {said}");
    }
}

/// Every row of `engine` refused for `why`, or held if `None`.
fn rows(engine: &Engine, why: Option<LapProblem>, what: &str) {
    let laps = engine.scene().pattern.laps().laps();
    assert!(!laps.is_empty(), "{what}");
    assert!(laps.iter().all(|l| l.problem == why), "{what}: {laps:?}");
}

#[test]
fn a_dart_in_the_way() {
    let mut engine = banded("gonna-piega");
    buttons(&mut engine, BACK, Some(12), 1);
    rows(&engine, None, "far");
    assert_eq!(engine.scene().pattern.bands().bands()[0].piece.lap_mm, 15.0);
    // Refused while the band has its laps, then taken off and put on again.
    dart_near_the_centre(&mut engine);
    for gesture in [2, 3] {
        rows(&engine, Some(LapProblem::Shape), "near");
        is_of_an_opening(&mut engine, "a dart");
        buttons(&mut engine, BACK, None, gesture);
        buttons(&mut engine, BACK, Some(12), 10 + gesture);
    }
}

#[test]
fn too_short_for_two_buttons() {
    let mut engine = deep_neckline();
    // Two of 12 mm fit, of 30 they do not: from a row that holds to one that does not, and back.
    for (gesture, mm) in [(1, 30), (2, 12), (3, 30)] {
        buttons(&mut engine, FRONT, Some(mm), gesture);
        if mm == 30 {
            rows(&engine, Some(LapProblem::Short), "30 mm");
            is_of_an_opening(&mut engine, "short");
        } else {
            rows(&engine, None, "12 mm");
            assert_eq!(engine.scene().pattern.bands().bands()[0].piece.lap_mm, 15.0);
        }
    }
}

#[test]
fn a_centre_under_the_crotch() {
    for curve in [FRONT, BACK] {
        let mut engine = banded("pantaloni");
        buttons(&mut engine, curve, Some(12), 1);
        rows(&engine, Some(LapProblem::Crotch), "trousers");
        is_of_an_opening(&mut engine, "trousers");
    }
}

/// The band on the neckline of a dress: the bodice is buttoned, the skirt goes on open.
#[test]
fn a_centre_that_goes_on_open() {
    let mut engine = banded("abito");
    buttons(&mut engine, FRONT, Some(12), 1);
    rows(&engine, None, "dress");
    let edge = EdgeKey {
        piece: PieceId(2),
        curve: FRONT,
    };
    let kind = Some(CentreKind::Open);
    edit(&mut engine, Edit::SetEdgeCentre { edge, kind });
    rows(&engine, Some(LapProblem::Beyond), "dress");
    is_of_an_opening(&mut engine, "dress");
}
