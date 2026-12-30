//! A top and a skirt that do not touch, in one document, and each of the two alone: what
//! `apart_rest.rs` and `apart_pattern.rs` share (`docs/plans/M8-agio-vita.md`, "Due capi in un
//! documento"). By path, with `../examples/make_golden.rs` as `make_golden` at the root of the
//! test.

use mou_core::{
    Command, CurveKind, Document, Edit, EditLabel, Engine, LandmarkKey, NodeId, RefLineKey,
};

use crate::make_golden::{
    add_curve, add_piece, apply, document_json, engine_at_golden_size, lines, on_middle_line,
    position,
};

const BODICE: &str = include_str!("../../../../tests/golden/corpetto-piega/project.json");

/// The bare body between the hem of the top and the rim of the skirt, mm.
pub const GAP_MM: f32 = 25.0;
/// The rim of the top without straps, as in `strapless_rest.rs`.
const RIM_MM: f32 = 25.0;
const UNDER_ARM_MM: f32 = 25.0;
/// The lines down: the centres, two princess lines and the side, degrees from the front.
const DOWN: [f32; 5] = [0.0, 32.0, 90.0, 145.0, 180.0];

/// Half a tube of four pieces with its lines round at `heights`, and its hem `drop` mm lower.
// Exact: the angles and the height are the very numbers passed in.
#[allow(clippy::float_cmp)]
fn tube(e: &mut Engine, heights: &[f32], drop: f64) {
    let bust = lines::line_height(e, RefLineKey::Bust);
    let under = e.scene().body.landmark(LandmarkKey::UnderarmL).y - UNDER_ARM_MM;
    let nodes: Vec<Vec<NodeId>> = heights
        .iter()
        .map(|&y| {
            DOWN.map(|deg| {
                let y = if deg < 90.0 { y } else { y.min(under) };
                let mut at = lines::torso_point(e, y, deg);
                if deg == 0.0 || deg == 180.0 {
                    at = on_middle_line(e, position(e, at));
                } else if deg < 90.0 && y == bust {
                    at = lines::landmark(e, LandmarkKey::BustApexL);
                }
                lines::add_node(e, at)
            })
            .to_vec()
        })
        .collect();
    let spline = CurveKind::Spline;
    add_curve(e, spline, nodes[0].clone());
    let hem = add_curve(e, spline, nodes[nodes.len() - 1].clone());
    // The mirror closes it at the centres.
    for k in 1..DOWN.len() - 1 {
        add_curve(e, spline, nodes.iter().map(|row| row[k]).collect());
    }
    let y = f32::midpoint(heights[heights.len() - 2], heights[heights.len() - 1]);
    for k in 0..DOWN.len() - 1 {
        let at = lines::torso_point(e, y, f32::midpoint(DOWN[k], DOWN[k + 1]));
        add_piece(
            e,
            ["Davanti", "Fianco davanti", "Fianco dietro", "Dietro"][k],
            at,
        );
    }
    if drop > 0.0 {
        let edit = Edit::SetCurveDrop {
            curve: hem,
            mm: drop,
        };
        apply(e, edit, EditLabel::SetHemDrop);
    }
}

fn mirror(e: &mut Engine, on: bool) {
    e.submit(Command::Edit {
        edit: Edit::SetSymmetry { on },
        gesture: None,
    });
    e.process();
}

/// A skirt with its rim `under` mm under the waist.
fn skirt(e: &mut Engine, under: f32) {
    let [waist, hips] = [RefLineKey::Waist, RefLineKey::Hips].map(|key| lines::line_height(e, key));
    tube(e, &[waist - under, f32::midpoint(waist, hips), hips], 200.0);
}

/// The skirt alone, under a top without straps, under the golden bodice (to the waist: the skirt
/// starts lower), and alone there.
pub fn documents() -> [(&'static str, String); 4] {
    let alone = |under| {
        let e = &mut engine_at_golden_size();
        skirt(e, under);
        mirror(e, true);
        document_json(e.document())
    };
    [
        ("gonna", alone(0.0)),
        ("fascia", two().0),
        ("corpetto", two_with_shoulders().0),
        ("gonna-bassa", alone(GAP_MM)),
    ]
}

/// How many pieces, lines and nodes of a document are those of its top: the first, the skirt was
/// drawn after.
#[derive(Clone, Copy, Debug)]
pub struct Top {
    pieces: usize,
    curves: usize,
    nodes: usize,
}

impl Top {
    fn of(doc: &Document) -> Self {
        Self {
            pieces: doc.pieces.ids().len(),
            curves: doc.lines.curve_ids().len(),
            nodes: doc.lines.node_ids().len(),
        }
    }
}

/// A top without straps and a skirt at the waist, [`GAP_MM`] under its hem.
pub fn two() -> (String, Top) {
    let e = &mut engine_at_golden_size();
    let [bust, waist] = [RefLineKey::Bust, RefLineKey::Waist].map(|key| lines::line_height(e, key));
    tube(e, &[bust + RIM_MM, bust, waist + GAP_MM], 0.0);
    let top = Top::of(e.document());
    skirt(e, 0.0);
    mirror(e, true);
    (document_json(e.document()), top)
}

/// The golden bodice, which goes over the shoulders and down to the waist, and a skirt that starts
/// [`GAP_MM`] under it.
pub fn two_with_shoulders() -> (String, Top) {
    let e = &mut Engine::new();
    e.submit(Command::LoadDocument {
        json: BODICE.to_owned(),
    });
    e.settle();
    let top = Top::of(e.document());
    skirt(e, GAP_MM);
    (document_json(e.document()), top)
}

/// The document `json` with one of its two garments alone: the top, or the skirt. The pieces, the
/// lines and the nodes of the other are taken away; those left are where they were, with their
/// ids.
pub fn alone(json: &str, top: Top, keep_top: bool) -> String {
    let e = &mut Engine::new();
    e.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    e.settle();
    let doc = e.document();
    let all = Top::of(doc);
    let of = |count: usize, len: usize| if keep_top { count..len } else { 0..count };
    let pieces = doc.pieces.ids()[of(top.pieces, all.pieces)].to_vec();
    let curves = doc.lines.curve_ids()[of(top.curves, all.curves)].to_vec();
    let nodes = doc.lines.node_ids()[of(top.nodes, all.nodes)].to_vec();
    let edits = (pieces.into_iter())
        .map(|id| (Edit::RemovePiece { id }, EditLabel::RemovePiece))
        .chain((curves.into_iter()).map(|id| (Edit::RemoveCurve { id }, EditLabel::DeleteLine)))
        .chain((nodes.into_iter()).map(|id| (Edit::RemoveNode { id }, EditLabel::DeleteNode)));
    for (edit, label) in edits {
        apply(e, edit, label);
    }
    e.settle();
    let left = Top::of(e.document());
    let wanted = |top: usize, all: usize| if keep_top { top } else { all - top };
    assert_eq!(left.pieces, wanted(top.pieces, all.pieces), "the pieces");
    assert_eq!(left.curves, wanted(top.curves, all.curves), "the lines");
    assert_eq!(left.nodes, wanted(top.nodes, all.nodes), "the nodes");
    document_json(e.document())
}
