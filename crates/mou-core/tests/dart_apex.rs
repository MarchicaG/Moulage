//! A dart drawn as a V with **one** line whose apex is snapped to a landmark (review of M3,
//! tappa A, A1): the bodice with a V on its waist, the apex moved onto the point of the bust,
//! which is a vertex of the body.
//!
//! The corner of such a V is a node of its line, and the cut is told which points of a path
//! are nodes (`mou_mesh::cut::overlay_with_nodes`): at the three sizes of the checks the V of
//! one line is the dart of the same V drawn with two lines. The same pieces, the same
//! outline, one seam of kind dart with its letter and its notches, a cap over the mouth and
//! the same cutting line, to the bit. A cut that is not told the nodes leaves the two legs
//! as one edge, as it did before: 283 mm of free edge at size 44, offered as a hem.
//!
//! The cut is made here, from the curves of the engine and their nodes, with and without
//! them; and on the table of the engine, whose cut is told the nodes (`scene/pieces.rs`,
//! M3-T16): there the V of one line is a dart with its letter, its notches and its cap, the
//! table of the V of two lines, and that of a new engine with the same document.

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

// Also a module of `make_golden`, which keeps it private.
#[allow(clippy::duplicate_mod)]
#[path = "common/lines.rs"]
mod lines;

use glam::DVec3;
use make_golden::{CHECK_SIZES, apply_size};
use mou_core::{
    Command, CurveId, CurveKind, Edit, EditLabel, Engine, Event, FlattenIssueKind, LandmarkKey,
    Mode, NodeId, Paper, PatternEdgeKind, PatternView, SeamKind as SeamKindView, UiUpdate,
};
use mou_mesh::PathPoint;
use mou_mesh::cut::{CutCurve, CutMesh, CutWorkspace, Overlay, cut, overlay, overlay_with_nodes};
use mou_pattern::allowance::{
    AllowanceWorkspace, Allowances, CutLine, Sewing, centre_x, cut_line_with,
};
use mou_pattern::flatten::FlattenJob;
use mou_pattern::outline::{OutlineWorkspace, PatternPiece, outline};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, RimKind, extract};
use mou_pattern::seams::{SeamInput, SeamKind, SeamTable, letters, seams};

/// The bodice of the review of M2 (N2): a wide V on the waist of the front, lines 7 and 8,
/// from 38% and 62% of the front waist to 90 mm towards the bust point. Size 44.
const V_WAIST_BODICE: &str = include_str!("data/v_waist_bodice.json");

/// The two legs of the V of [`V_WAIST_BODICE`].
const V_WAIST_LEGS: [CurveId; 2] = [CurveId(7), CurveId(8)];

fn apply(engine: &mut Engine, edit: Edit, label: EditLabel) {
    engine
        .apply_line_edit(edit, None, label)
        .unwrap_or_else(|reason| panic!("a valid edit: {reason:?}"));
}

/// A new taut line through `nodes`, which are there.
fn taut(engine: &mut Engine, nodes: Vec<NodeId>) -> CurveId {
    let id = engine.new_curve_id().expect("ids left");
    let kind = CurveKind::Geodesic;
    apply(
        engine,
        Edit::AddCurve { id, kind, nodes },
        EditLabel::DrawLine,
    );
    id
}

/// The bodice at `size` with its V drawn again, with one line through mouth, apex, mouth or
/// with two drawn the same way, and the apex moved onto the point of the bust. Returns the
/// lines of the V.
fn bodice_with_the_apex_on_the_bust(one: bool, size: u32) -> (Engine, Vec<CurveId>) {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: V_WAIST_BODICE.to_owned(),
    });
    engine.process();
    let nodes_of = |engine: &Engine, id: CurveId| {
        let lines = &engine.document().lines;
        lines.curve(id).expect("a leg of the V").nodes.to_vec()
    };
    let legs = V_WAIST_LEGS.map(|id| nodes_of(&engine, id));
    // Each leg from its mouth to the apex, which the two share.
    let apex = legs[0][1];
    assert_eq!(
        (legs[0].len(), legs[1].len(), legs[1][1]),
        (2, 2, apex),
        "{legs:?}"
    );
    let nodes = [legs[0][0], apex, legs[1][0]];
    narrow_the_mouth(&mut engine, [nodes[0], nodes[2]]);
    for id in V_WAIST_LEGS {
        apply(&mut engine, Edit::RemoveCurve { id }, EditLabel::DeleteLine);
    }
    let lines = if one {
        vec![taut(&mut engine, nodes.to_vec())]
    } else {
        vec![
            taut(&mut engine, nodes[..2].to_vec()),
            taut(&mut engine, nodes[1..].to_vec()),
        ]
    };
    let at = lines::landmark(&engine, LandmarkKey::BustApexL);
    apply(
        &mut engine,
        Edit::MoveNode { id: apex, at },
        EditLabel::MoveNode,
    );
    engine.update_graph();
    apply_size(&mut engine, size, 50);
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
    (engine, lines)
}

/// How much of the mouth of the V of the document is left: with its apex on the point of
/// the bust the wedge of [`V_WAIST_BODICE`], a quarter of the front waist, opens wider on
/// paper than its legs are long, which is an opening and not a dart.
const MOUTH_LEFT: f64 = 0.4;

/// Moves the second mouth of the V along the waist towards the first, to [`MOUTH_LEFT`] of
/// the way. The mouths are nodes of the waist: the line follows.
fn narrow_the_mouth(engine: &mut Engine, mouths: [NodeId; 2]) {
    engine.update_graph();
    let waist = engine
        .document()
        .lines
        .curve_ids()
        .iter()
        .copied()
        .find(|&id| {
            let nodes = &engine.document().lines.curve(id).expect("a line").nodes;
            mouths.iter().all(|mouth| nodes.contains(mouth))
        })
        .expect("the waist passes through the two mouths");
    let nodes = engine.document().lines.curve(waist).expect("the waist");
    let place = |node: NodeId| nodes.nodes.iter().position(|&n| n == node).expect("a node");
    let places = mouths.map(place);
    let at = {
        let scene = engine.scene();
        let path = scene.curves.get(waist).expect("derived").path();
        let [from, to] = places.map(|k| f64::from(path.node_index[k]));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let index = (from + (to - from) * MOUTH_LEFT).round() as usize;
        mou_core::scene::path_point_anchor(scene.body.topology(), &path.path.points[index])
            .expect("a point of the body")
    };
    apply(
        engine,
        Edit::MoveNode { id: mouths[1], at },
        EditLabel::MoveNode,
    );
}

/// A piece of the document, flattened and outlined.
struct Part {
    id: u32,
    region: u32,
    mesh: PieceMesh,
    pos: Vec<DVec3>,
    outline: PatternPiece,
}

/// The cut of the curves of the engine, told their nodes or not.
fn cut_of(engine: &Engine, nodes: bool) -> CutMesh {
    let scene = engine.scene();
    let body = &scene.body;
    let lines: Vec<_> = scene
        .curves
        .curves()
        .iter()
        .filter(|c| c.error().is_none() && !c.path().path.points.is_empty())
        .collect();
    let curves: Vec<CutCurve<'_>> = lines
        .iter()
        .map(|c| CutCurve {
            key: c.id().0,
            path: &c.path().path,
        })
        .collect();
    let node_lists: Vec<&[u32]> = lines
        .iter()
        .map(|c| c.path().node_index.as_slice())
        .collect();
    let mut ws = CutWorkspace::new();
    let mut ov = Overlay::new();
    if nodes {
        overlay_with_nodes(body.topology(), &curves, &node_lists, &mut ws, &mut ov);
    } else {
        overlay(body.topology(), &curves, &mut ws, &mut ov);
    }
    assert_eq!(ov.defects(), &[], "every line cuts");
    let mut mesh = CutMesh::new();
    assert_eq!(
        cut(body.topology(), body.positions(), &ov, &mut ws, &mut mesh),
        Ok(())
    );
    mesh
}

/// The pieces of the document in the order of their ids, from `cut`.
fn parts_of(engine: &Engine, cut: &CutMesh, what: &str) -> Vec<Part> {
    let body = &engine.scene().body;
    let mut ws = PieceWorkspace::new();
    let mut job = FlattenJob::new();
    let mut outline_ws = OutlineWorkspace::new();
    engine
        .document()
        .pieces
        .iter()
        .map(|piece| {
            let seed = body.surface_point(piece.seed).expect("a seed on the body");
            let region = cut.region_at(seed).expect("a region under the seed");
            let mut mesh = PieceMesh::new();
            assert_eq!(
                extract(cut, region, &mut ws, &mut mesh),
                Ok(()),
                "{what} {}",
                piece.name
            );
            let mut pos: Vec<DVec3> = Vec::new();
            mesh.positions(body.topology(), body.positions(), &mut pos);
            assert_eq!(job.start(&mesh, &pos, None), Ok(()), "{what}");
            assert!(job.advance(u32::MAX), "{what}");
            let mut printed = PatternPiece::new();
            outline(&mesh, job.flat(), &mut outline_ws, &mut printed);
            assert!(!printed.is_empty(), "{what} {}", piece.name);
            Part {
                id: piece.id.0,
                region,
                mesh,
                pos,
                outline: printed,
            }
        })
        .collect()
}

fn seam_table(parts: &[Part]) -> SeamTable {
    let inputs: Vec<SeamInput<'_>> = parts
        .iter()
        .map(|part| SeamInput {
            id: part.id,
            region: part.region,
            mesh: &part.mesh,
            outline: &part.outline,
            base: &part.outline,
            centre: &[],
            fullness: &[],
        })
        .collect();
    let mut table = SeamTable::new();
    seams(&inputs, &mut table);
    table
}

/// What is sewn to what, and the legs of every piece.
type Sewn = (Vec<(SeamKind, [(u32, u32); 2])>, Vec<[u32; 2]>);

fn sewn(table: &SeamTable, pieces: usize) -> Sewn {
    let seams = table
        .seams
        .iter()
        .map(|s| (s.kind, s.sides.map(|side| (side.piece, side.edge))))
        .collect();
    let legs = (0..pieces).flat_map(|k| table.legs_of(k)).collect();
    (seams, legs)
}

/// The edges of the outline of `part` along the line `line`.
fn edges_along(part: &Part, line: CurveId) -> Vec<usize> {
    let along = |k: &usize| CurveId(part.outline.edges[*k].curve) == line;
    (0..part.outline.edges.len()).filter(along).collect()
}

#[test]
#[allow(clippy::too_many_lines)]
fn a_v_of_one_line_with_its_apex_on_the_bust_point_is_the_dart_of_two_lines() {
    let mut ws = AllowanceWorkspace::new();
    for size in CHECK_SIZES {
        let what = format!("V of one line to the bust point, {size}");
        let (one, line) = bodice_with_the_apex_on_the_bust(true, size);
        let (two, _) = bodice_with_the_apex_on_the_bust(false, size);
        assert_eq!(line.len(), 1);

        // The apex is a vertex of the body: the landmark, and a node of the line.
        let derived = one.scene().curves.get(line[0]).expect("derived");
        let path = derived.path();
        assert_eq!(path.node_index.len(), 3, "{what}");
        let apex = path.path.points[path.node_index[1] as usize];
        assert!(matches!(apex, PathPoint::Vertex(_)), "{what}: {apex:?}");

        // Not told the nodes, the cut leaves the V as one edge of the front (A1): no dart,
        // no seam, the two legs a free edge.
        let blind = parts_of(&one, &cut_of(&one, false), &what);
        let whole = edges_along(&blind[0], line[0]);
        assert_eq!(whole.len(), 1, "{what}: without the nodes");
        let unsewn = seam_table(&blind);
        assert_eq!(unsewn.legs_of(0).count(), 0, "{what}");
        assert!(unsewn.seam_of(0, whole[0]).is_none(), "{what}");

        // Told the nodes: the pieces, the outline and the seams of the V of two lines.
        let (cut_one, cut_two) = (cut_of(&one, true), cut_of(&two, true));
        let (parts, twin) = (
            parts_of(&one, &cut_one, &what),
            parts_of(&two, &cut_two, &what),
        );
        let (table, table_two) = (seam_table(&parts), seam_table(&twin));
        assert_eq!(
            sewn(&table, parts.len()),
            sewn(&table_two, twin.len()),
            "{what}"
        );
        let legs: Vec<[u32; 2]> = table.legs_of(0).collect();
        let [[enter, leave]] = legs[..] else {
            panic!("{what}: legs {legs:?}");
        };
        let (front, front_two) = (&parts[0], &twin[0]);
        assert!(front.mesh.same_shape(&front_two.mesh), "{what}");
        assert_eq!(front.outline.points, front_two.outline.points, "{what}");
        for edge in [enter, leave] {
            let e = &front.outline.edges[edge as usize];
            assert_eq!(CurveId(e.curve), line[0], "{what}: the line of the V");
            assert!(matches!(e.kind, RimKind::Seam { .. }), "{what}");
        }
        // The two legs are one arc of the cut, divided at the node of the apex, where
        // the line turns by more than a dart must.
        let arcs = [enter, leave].map(|e| front.outline.edges[e as usize].arc);
        assert_eq!(arcs[0], arcs[1], "{what}: one arc");
        assert_eq!(
            (enter + 1) as usize % front.outline.edges.len(),
            leave as usize
        );
        let turns: Vec<f32> = cut_one.arcs[arcs[0] as usize]
            .edges
            .clone()
            .filter_map(|edge| cut_one.arc_node(edge))
            .collect();
        assert!(
            matches!(turns[..], [turn] if turn > 120.0),
            "{what}: {turns:?}"
        );

        // One seam of kind dart, with its letter, as long on paper as the line is on the
        // body from each mouth to the apex; the lengths of the twin, to the bit.
        let seam = table.seams[table.seam_of(0, enter as usize).expect("sewn") as usize];
        let seam_two = table_two.seams[seam.label as usize];
        assert_eq!(seam.kind, SeamKind::Dart, "{what}");
        assert_eq!(
            table.label_of(0, leave as usize),
            Some(seam.label),
            "{what}"
        );
        assert_eq!(
            seam.len_mm.map(f64::to_bits),
            seam_two.len_mm.map(f64::to_bits),
            "{what}"
        );
        let on_body = derived.length_mm();
        assert!(
            (seam.len_mm[0] + seam.len_mm[1] - on_body).abs() < 0.2,
            "{what}: legs {:?} for a line of {on_body} mm",
            seam.len_mm
        );
        // The notches of the twin; a pair on the legs, at the same fraction from the mouth.
        let marks = |table: &SeamTable| -> Vec<_> {
            table
                .notches_of(0)
                .iter()
                .map(|n| {
                    (
                        n.seam,
                        n.edge,
                        n.s_mm.to_bits(),
                        n.at.to_array().map(f64::to_bits),
                    )
                })
                .collect()
        };
        assert_eq!(marks(&table), marks(&table_two), "{what}: the notches");
        let pair: Vec<_> = table
            .notches_of(0)
            .iter()
            .filter(|n| n.seam == seam.label)
            .collect();
        assert_eq!(pair.len(), 2, "{what}: notches of the legs");
        let fractions = [0, 1].map(|k| pair[k].from_start_mm / seam.len_mm[k]);
        assert!((fractions[0] - fractions[1]).abs() < 1e-9, "{what}");

        // The cutting line: a cap over the mouth, the same bytes as the twin.
        let mut cut_line_of = |part: &Part| {
            let widths = vec![10.0; part.outline.edges.len()];
            let allowances = Allowances {
                widths: &widths,
                centre_x: centre_x(&part.mesh, &part.pos, &part.outline),
                centre: &[],
            };
            let mut line = CutLine::new();
            assert_eq!(
                cut_line_with(
                    &part.outline,
                    allowances,
                    Sewing {
                        legs: &legs,
                        free: &[]
                    },
                    &mut ws,
                    &mut line
                ),
                Ok(()),
                "{what}"
            );
            line
        };
        let cutting = cut_line_of(front);
        assert_eq!(cutting.darts.len(), 1, "{what}: a cap");
        assert_eq!(cutting.darts[0].edges, [enter, leave], "{what}");
        assert_eq!(cutting, cut_line_of(front_two), "{what}: the cutting line");
        println!(
            "{what}: seam {} of legs {:.2} and {:.2} mm ({:?}), the line turns by {:.1}°, \
             {} notches; without the nodes one edge of {:.1} mm",
            letters(seam.label),
            seam.len_mm[0],
            seam.len_mm[1],
            seam.fit(),
            turns[0],
            pair.len(),
            blind[0].outline.edges[whole[0]].len_mm,
        );
    }
}

/// The table as the UI receives it, once nothing is pending, and its geometry.
fn table_of(engine: &mut Engine) -> (PatternView, Vec<f32>) {
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
    engine.mark_all_dirty();
    engine.process();
    let json = engine
        .write_update_json()
        .expect("a full update")
        .to_owned();
    let update: UiUpdate = serde_json::from_str(&json).expect("an update");
    let view = update.pattern.expect("the table");
    (view, engine.pattern_geometry().to_vec())
}

/// The bytes of the PDF of the table in A4, which must print.
fn pdf_of(engine: &mut Engine, what: &str) -> Vec<u8> {
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let json = engine.write_update_json().expect("an update").to_owned();
    let update: UiUpdate = serde_json::from_str(&json).expect("an update");
    assert!(
        update
            .events
            .iter()
            .any(|e| matches!(e, Event::ExportReady { .. })),
        "{what}: printed: {:?}",
        update.events
    );
    let pdf = engine.take_export();
    assert!(pdf.starts_with(b"%PDF-"), "{what}: a PDF");
    pdf
}

/// The case of the review (A1) on the table of the engine: the V of one line with its apex
/// on the point of the bust shows as a dart, with a letter, a pair of notches and a cap; the
/// outline, the cutting line and the notches of the V of two lines, to the bit; and the table
/// and the PDF of a new engine with the same document.
#[test]
#[allow(clippy::too_many_lines)]
fn on_the_table_the_v_of_one_line_to_the_bust_point_is_a_dart() {
    for size in CHECK_SIZES {
        let what = format!("V of one line to the bust point on the table, {size}");
        let (mut one, line) = bodice_with_the_apex_on_the_bust(true, size);
        let (mut two, _) = bodice_with_the_apex_on_the_bust(false, size);
        let (view, geometry) = table_of(&mut one);
        let (view_two, geometry_two) = table_of(&mut two);
        let points = |geometry: &[f32], span: mou_core::Span| -> Vec<u32> {
            let at = 2 * span.offset as usize;
            geometry[at..at + 2 * span.count as usize]
                .iter()
                .map(|v| v.to_bits())
                .collect()
        };

        // The front: the two legs are edges of kind dart along the line, side by side,
        // without a margin, one seam of kind dart with its letter.
        let piece = view
            .pieces
            .iter()
            .find(|p| p.edges.iter().any(|e| e.curve == line[0]))
            .expect("the front");
        assert_eq!(piece.refused, None, "{what}");
        assert!(
            matches!(
                piece.issue,
                None | Some(FlattenIssueKind::Snug | FlattenIssueKind::Loose)
            ),
            "{what}: {:?}",
            piece.issue
        );
        let legs: Vec<u32> = (0..piece.edges.len())
            .filter(|&k| piece.edges[k].curve == line[0])
            .map(|k| u32::try_from(k).expect("few edges"))
            .collect();
        assert_eq!(legs.len(), 2, "{what}: two legs, not one free edge");
        for &k in &legs {
            let e = &piece.edges[k as usize];
            assert_eq!(e.kind, PatternEdgeKind::Dart, "{what}: a leg is a dart");
            assert_eq!((e.allowance_mm, e.hem), (0.0, false), "{what}");
        }
        let dart: Vec<_> = view
            .seams
            .iter()
            .filter(|s| {
                s.sides.map(|side| (side.piece, side.edge))
                    == [(piece.id, legs[0]), (piece.id, legs[1])]
            })
            .collect();
        assert_eq!(dart.len(), 1, "{what}: the seam of the legs");
        assert_eq!(dart[0].kind, SeamKindView::Dart, "{what}");

        // The V of two lines: the same seams, outline, cutting line and notches.
        let seams_of = |view: &PatternView| -> Vec<_> {
            view.seams
                .iter()
                .map(|s| {
                    (
                        s.label,
                        s.kind,
                        s.sides.map(|side| (side.piece, side.edge)),
                        s.diff_mm,
                    )
                })
                .collect()
        };
        assert_eq!(seams_of(&view), seams_of(&view_two), "{what}: the seams");
        let twin = view_two
            .pieces
            .iter()
            .find(|p| p.id == piece.id)
            .expect("the front of two lines");
        for (name, a, b) in [
            ("outline", piece.outline, twin.outline),
            ("cut line", piece.cut_line, twin.cut_line),
            ("notches", piece.notches, twin.notches),
        ] {
            assert_eq!(
                points(&geometry, a),
                points(&geometry_two, b),
                "{what}: the {name}"
            );
        }
        let cut = one.scene().pattern.cut_line(piece.id).expect("a cut line");
        assert!(
            cut.darts.iter().any(|cap| cap.edges == [legs[0], legs[1]]),
            "{what}: the cap of the V"
        );
        let notched = (piece.notches.count / 2) as usize;
        assert!(notched >= 2, "{what}: notches");

        // A new engine with the same document: the same table and the same PDF.
        let json = serde_json::to_string(one.document()).expect("a document");
        let mut fresh = Engine::new();
        fresh.submit(Command::LoadDocument { json });
        let (mut fresh_view, fresh_geometry) = table_of(&mut fresh);
        fresh_view.revision = view.revision;
        assert_eq!(view, fresh_view, "{what}: the table of a new engine");
        assert!(geometry == fresh_geometry, "{what}: its geometry");
        let pdf = pdf_of(&mut one, &what);
        assert!(
            pdf == pdf_of(&mut fresh, &what),
            "{what}: the bytes of the PDF"
        );
    }
}
