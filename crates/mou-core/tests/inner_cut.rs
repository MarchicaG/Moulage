//! A line that goes on into a piece past the last line it meets and ends there (D31, review
//! M2-a m5): from 10 mm on it cuts the piece, and on the pattern the cut is a dart (D34). The
//! body marks its free end and the lines view says how far it goes in (`innerCutMm`); a
//! shorter stretch is a tail that cuts nothing, and neither is said.
//!
//! On the torso grid of `common/lines.rs` at the default size: a piece in the front cell
//! between the bust and the underbust, and a taut line down that cell from 15 mm above the
//! bust line to 40 mm below it, then moved to end 4 mm below it.

#[path = "common/lines.rs"]
mod lines;

use glam::Vec3A;
use mou_core::scene::LineSeg;
use mou_core::{
    Anchor, Command, CurveId, CurveKind, Edit, EditLabel, Engine, Mode, PieceStatus, theme,
};

/// Angle around the torso of the line, degrees: inside the first sector (0° to 40°).
const ANGLE_DEG: f32 = 20.0;

fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the engine never settles"
    );
}

/// The height of the bust line of the document (its first curve) where the vertical at
/// [`ANGLE_DEG`] meets it, mm.
fn bust_height(engine: &Engine) -> f32 {
    let curves = &engine.scene().curves;
    let bust = curves.get(CurveId(0)).expect("the bust line");
    let probe = position(
        engine,
        lines::torso_point(
            engine,
            lines::line_height(engine, mou_core::RefLineKey::Bust),
            ANGLE_DEG,
        ),
    );
    bust.polyline()
        .points
        .iter()
        .min_by(|a, b| {
            let flat = |p: &&Vec3A| (p.x - probe.x).hypot(p.z - probe.z);
            flat(a).total_cmp(&flat(b))
        })
        .expect("the bust line has points")
        .y
}

fn position(engine: &Engine, at: Anchor) -> Vec3A {
    let body = &engine.scene().body;
    let surface = body.surface();
    body.surface_point(at)
        .expect("a point of the body")
        .position(surface.topo, surface.pos)
}

/// The marks of free ends in the draw list (their outer discs).
/// A disc is a segment from a point to the same point, to the bit.
#[allow(clippy::float_cmp)]
fn marks(engine: &Engine) -> Vec<Vec3A> {
    let colour = theme::unorm(theme::INNER_CUT_END, 1.0);
    let segs: &[LineSeg] = &engine.scene().draw.segs;
    segs.iter()
        .filter(|s| s.color == colour && s.a == s.b)
        .map(|s| Vec3A::from(s.a))
        .collect()
}

fn said(engine: &Engine, id: CurveId) -> Option<f64> {
    engine
        .lines_view()
        .curves
        .iter()
        .find(|c| c.id == id)
        .expect("the line is listed")
        .inner_cut_mm
}

#[test]
fn a_line_that_ends_inside_a_piece_marks_its_free_end() {
    let mut engine = Engine::new();
    settle(&mut engine);
    let seeds = lines::torso_grid(&mut engine);
    let piece = engine.new_piece_id().expect("ids left");
    engine
        .apply_line_edit(
            Edit::AddPiece {
                id: piece,
                seed: seeds[0],
                name: Box::new("Davanti".to_owned()),
            },
            None,
            EditLabel::AddPiece,
        )
        .expect("a piece");
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    assert_eq!(engine.scene().pieces.status(piece).0, PieceStatus::Ok);
    // The tails of the grid above the bust and below the hips are in no piece.
    assert_eq!(engine.scene().pieces.inner_cuts(), []);
    assert_eq!(marks(&engine), []);

    let y = bust_height(&engine);
    let start = lines::torso_point(&engine, y + 15.0, ANGLE_DEG);
    let end = lines::torso_point(&engine, y - 40.0, ANGLE_DEG);
    let (line, nodes) = lines::add_curve(&mut engine, CurveKind::Geodesic, &[start, end], false);
    settle(&mut engine);

    // The piece is still a piece: a cut from its edge leaves it a disc.
    assert_eq!(engine.scene().pieces.status(piece).0, PieceStatus::Ok);
    let cuts = engine.scene().pieces.inner_cuts();
    assert_eq!(cuts.len(), 1, "{cuts:?}");
    assert_eq!((cuts[0].curve, cuts[0].piece), (line, piece));
    let mm = said(&engine, line).expect("the line says it cuts into the piece");
    assert!((30.0..50.0).contains(&mm), "{mm} mm into the piece");
    assert_eq!(engine.scene().pieces.inner_cut_mm(line), Some(mm));
    // One mark, at the end of the line.
    let marked = marks(&engine);
    assert_eq!(marked.len(), 1);
    let off = marked[0].distance(position(&engine, end));
    assert!(off < 0.5, "the mark is {off} mm from the end of the line");
    // The lines of the grid say nothing.
    for c in &engine.lines_view().curves {
        if c.id != line {
            assert_eq!(c.inner_cut_mm, None, "line {:?}", c.id);
        }
    }

    // Moved to end 4 mm past the bust line: a tail, ignored.
    let short = lines::torso_point(&engine, y - 4.0, ANGLE_DEG);
    lines::move_node(&mut engine, nodes[1], short, 7);
    settle(&mut engine);
    assert_eq!(said(&engine, line), None);
    assert_eq!(engine.scene().pieces.inner_cuts(), []);
    assert_eq!(marks(&engine), []);

    // Undo brings the cut back, and the mark.
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert!(said(&engine, line).is_some());
    assert_eq!(marks(&engine).len(), 1);

    // Without the piece there is nothing to cut into.
    engine
        .apply_line_edit(
            Edit::RemovePiece { id: piece },
            None,
            EditLabel::RemovePiece,
        )
        .expect("a piece removed");
    settle(&mut engine);
    assert_eq!(said(&engine, line), None);
    assert_eq!(marks(&engine), []);
}
