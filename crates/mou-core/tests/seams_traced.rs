//! Garments traced with the edits of the engine whose seams are not between two pieces
//! along one line (review of M2, M2 and m8), at the nine sizes of the table:
//!
//! - a skirt with a front dart **drawn as a V**: two taut lines from two nodes of the waist
//!   to one point, askew, the wedge between them not a piece. The two legs are one seam of
//!   kind dart, with a letter and a pair of notches; it says by how much the legs differ,
//!   which is what the two lines differ by on the body; told of the legs, the cutting line
//!   caps the mouth of the wedge as that of a dart. With the wedge made a piece, the legs
//!   are seams with it, as they were. The engine shows the seam and its difference with
//!   no change of its own.
//! - a skirt **in one piece**, all the way round the body between the waist and the hip
//!   line, opened by one line down the side: the piece is sewn to itself along that line.
//!   One seam between the piece and itself, its two sides as long as each other; a cutting
//!   line with the margins asked for on the two edges of the seam (before, each edge was
//!   taken for a dart of its own and no margin gave a cutting line: `cutPinched`).
//!
//! On the table of the engine, at the three sizes of the checks, both show as they are sewn
//! (`what_the_user_sees_of_a_v_and_of_a_tube`): the legs of the V are edges of kind dart
//! without a margin, under a cap; the two edges of the tube are a seam with the margin of
//! their edge; letters, notches, the warnings of the print and the PDF follow.
//!
//! The rule that tells a V from an opening reads the outlines **before the hems** (review 3
//! of M2, N2): a bodice with a wide V on its waist, which at size 54 is at the limit of the
//! rule and has a leg that faces down, keeps the same seams whatever hem is put on the line
//! of that leg, at the level of the pieces and on the table of the engine.
//!
//! A V drawn with **one** taut line through three nodes, mouth, apex, mouth, is the dart
//! of two lines: on the waist of the skirt and on the hem of a bodice, at the three sizes
//! of the checks, the same outline, the same seam with its letter and its notches, the same
//! cap and the same cutting line to the bit as the same V drawn with two lines; on the
//! table of the engine too, under a lengthened hem.
//!
//! Kept here for the reason `piece_golden.rs` is: this crate is the first that has the
//! engine and the pieces together.

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

// Also a module of `make_golden`, which keeps it private.
#[allow(clippy::duplicate_mod)]
#[path = "common/lines.rs"]
mod lines;

use glam::DVec3;
use make_golden::{
    CHECK_SIZES, GOLDEN_SIZE, SKIRT_BACK_DARTS, WaistDart, apply_size, build_skirt_with,
    engine_at_golden_size,
};
use mou_core::{
    Anchor, Command, CurveId, CurveKind, DEFAULT_ALLOWANCE_MM, EdgeKey, Edit, EditLabel, Engine,
    Event, GestureId, Mode, NodeId, Paper, PatternEdgeKind, PatternView, PieceId, PrintWarning,
    RefLineKey, SeamKind as SeamKindView, UiUpdate,
};
use mou_pattern::allowance::{
    AllowanceWorkspace, Allowances, CutLine, NotchMarkKind, Sewing, centre_x, cut_line,
    cut_line_with, notch_marks,
};
use mou_pattern::flatten::FlattenJob;
use mou_pattern::hem::{
    HEM_DROP_MAX_MM, HemWorkspace, copy_piece, drop_hem, free_edges, hem_edges,
};
use mou_pattern::outline::{OutlineWorkspace, PatternPiece, outline};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, RimKind, extract};
use mou_pattern::seams::{SEAM_TOL_MM, SeamFit, SeamInput, SeamKind, SeamTable, letters, seams};

/// The sizes of the table.
const ALL_SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

/// A printed edge against the line on the body, and the two sides of a seam that are one
/// line of the body, mm.
const SIDES_MM: f64 = 0.1;

/// A piece of the document, flattened and outlined.
struct Part {
    id: u32,
    #[allow(dead_code)]
    name: String,
    region: u32,
    mesh: PieceMesh,
    pos: Vec<DVec3>,
    outline: PatternPiece,
}

/// The pieces of the document in the order of their ids.
fn parts_of(engine: &Engine, what: &str) -> Vec<Part> {
    let scene = engine.scene();
    let cut = scene.pieces.mesh().expect("the cut of the current lines");
    let body = &scene.body;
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
                name: piece.name.to_owned(),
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

/// Brings every curve of `engine` to its exact path on the body of `size`.
fn at_size(engine: &mut Engine, size: u32) {
    if size != GOLDEN_SIZE {
        apply_size(engine, size, 50);
    }
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
}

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

fn add_piece(engine: &mut Engine, name: &str, seed: Anchor) -> PieceId {
    let id = engine.new_piece_id().expect("ids left");
    let name = Box::new(name.to_owned());
    apply(
        engine,
        Edit::AddPiece { id, seed, name },
        EditLabel::AddPiece,
    );
    id
}

/// The table as the UI receives it, once nothing is pending.
fn table_of(engine: &mut Engine) -> UiUpdate {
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
    serde_json::from_str(&json).expect("an update")
}

/// The skirt of the recipe with, in front, a dart drawn as a V: two taut lines from the
/// waist, 45% and 55% of the way from the centre front to the side, to the point 120 mm
/// straight below the first. Returns the engine, the two legs and the node of the apex.
fn skirt_with_a_v() -> (Engine, [CurveId; 2]) {
    let mut engine = engine_at_golden_size();
    let feet = [0.45, 0.55].map(|at| WaistDart { at, mm: 120.0 });
    build_skirt_with(&mut engine, &feet, SKIRT_BACK_DARTS);
    // The lines of the recipe: waist, hips, centres, side, then the darts in the order of
    // the waist. The second front dart goes, and a line from its foot to the tip of the
    // first takes its place.
    let ids = engine.document().lines.curve_ids().to_vec();
    let (first, second) = (ids[5], ids[6]);
    let nodes_of = |engine: &Engine, id: CurveId| {
        let lines = &engine.document().lines;
        lines.curve(id).expect("a dart").nodes.to_vec()
    };
    let (apex, foot) = (nodes_of(&engine, first)[1], nodes_of(&engine, second)[0]);
    apply(
        &mut engine,
        Edit::RemoveCurve { id: second },
        EditLabel::DeleteLine,
    );
    let leg = taut(&mut engine, vec![foot, apex]);
    engine.update_graph();
    (engine, [first, leg])
}

#[test]
#[allow(clippy::too_many_lines)]
fn a_dart_drawn_as_a_v_is_sewn_leg_to_leg_at_every_size() {
    let mut ws = AllowanceWorkspace::new();
    let mut off = 0;
    let mut worst: f64 = 0.0;
    for size in ALL_SIZES {
        let what = format!("V skirt {size}");
        let (mut engine, legs) = skirt_with_a_v();
        at_size(&mut engine, size);
        let parts = parts_of(&engine, &what);
        let table = seam_table(&parts);

        // The side, the back dart, and the V of the front (with its stem, if the two legs
        // leave the apex together): the legs are one seam of the front with itself.
        let v: Vec<[u32; 2]> = table.legs_of(0).collect();
        assert_eq!(v.len(), 1, "{what}: one V dart on the front");
        assert_eq!(table.legs_of(1).count(), 0, "{what}");
        let seam = table.seams[table.seam_of(0, v[0][0] as usize).expect("sewn") as usize];
        assert_eq!(seam.kind, SeamKind::Dart, "{what}");
        assert_eq!(
            seam.sides.map(|s| (s.piece, s.edge)),
            [(0, v[0][0]), (0, v[0][1])]
        );
        let front = &parts[0];
        // The length on the body of the line of each side, in the order of the sides.
        let on_body = v[0].map(|edge| {
            let curve = CurveId(front.outline.edges[edge as usize].curve);
            assert!(legs.contains(&curve), "{what}: a leg of the V");
            engine
                .scene()
                .curves
                .get(curve)
                .expect("derived")
                .length_mm()
        });
        assert_ne!(
            front.outline.edges[v[0][0] as usize].curve,
            front.outline.edges[v[0][1] as usize].curve,
            "{what}: two lines"
        );
        for edge in v[0] {
            assert!(matches!(
                front.outline.edges[edge as usize].kind,
                RimKind::Seam { .. }
            ));
            assert_eq!(table.label_of(0, edge as usize), Some(seam.label));
        }
        // What the seam says is what the two lines are on the body: the stem, if there is
        // one, is of both.
        let stem = table
            .seams
            .iter()
            .filter(|s| s.kind == SeamKind::Dart && s.sides[0].piece == 0 && s.label != seam.label)
            .map(|s| s.len_mm[0])
            .sum::<f64>();
        for (flat, body) in seam.len_mm.into_iter().zip(on_body) {
            assert!(
                (flat + stem - body).abs() < SIDES_MM,
                "{what}: a leg of {flat} mm (stem {stem}) for a line of {body} mm"
            );
        }
        let apart = on_body[1] - on_body[0];
        assert!((seam.diff_mm() - apart).abs() < SIDES_MM, "{what}");
        match seam.fit() {
            SeamFit::Off { mm } => {
                assert!(mm.abs() > SEAM_TOL_MM, "{what}");
                off += 1;
            }
            SeamFit::Matched => assert!(apart.abs() <= SEAM_TOL_MM + SIDES_MM, "{what}"),
            SeamFit::Unmeasured => panic!("{what}: not measured"),
        }
        worst = worst.max(seam.diff_mm().abs());
        // A pair of notches, one on each leg, at the same fraction from the mouth.
        let pair: Vec<_> = table
            .notches_of(0)
            .iter()
            .filter(|n| n.seam == seam.label)
            .collect();
        assert_eq!(pair.len(), 2, "{what}: notches of the legs");
        let fractions = [0, 1].map(|k| pair[k].from_start_mm / seam.len_mm[k]);
        assert!((fractions[0] - fractions[1]).abs() < 1e-9, "{what}");
        println!(
            "{what}: legs {} {:.2} and {:.2} mm ({:+.2}), on the body {:.2} and {:.2}; mouth \
             {:.1} mm; stem {stem:.1} mm",
            letters(seam.label),
            seam.len_mm[0],
            seam.len_mm[1],
            seam.diff_mm(),
            on_body[0],
            on_body[1],
            front.outline.edge_points(v[0][0] as usize)[0].distance(
                *front
                    .outline
                    .edge_points(v[0][1] as usize)
                    .last()
                    .expect("a leg")
            ),
        );

        // The cutting line: told of the legs, a cap over the mouth of the wedge, and the
        // notches of the legs are marks across them; not told, the legs are free edges.
        let widths = vec![10.0; front.outline.edges.len()];
        let allowances = Allowances {
            widths: &widths,
            centre_x: centre_x(&front.mesh, &front.pos, &front.outline),
            centre: &[],
        };
        let (mut plain, mut capped) = (CutLine::new(), CutLine::new());
        assert_eq!(
            cut_line(&front.outline, allowances, &mut ws, &mut plain),
            Ok(())
        );
        assert_eq!(
            cut_line_with(
                &front.outline,
                allowances,
                Sewing {
                    legs: &v,
                    free: &[]
                },
                &mut ws,
                &mut capped
            ),
            Ok(()),
            "{what}"
        );
        assert_eq!((plain.darts.len(), capped.darts.len()), (0, 1), "{what}");
        assert_eq!(capped.darts[0].edges[0], v[0][0], "{what}");
        assert_eq!(capped.darts[0].edges[1], v[0][1], "{what}");
        let mut marks = Vec::new();
        notch_marks(
            &front.outline,
            &widths,
            &capped,
            table.notches_of(0),
            &mut marks,
        );
        for mark in &marks {
            let notch = table.notches_of(0)[mark.notch as usize];
            if notch.seam == seam.label {
                assert_eq!(mark.kind, NotchMarkKind::Mark, "{what}");
            }
        }

        // The engine has the same seam, and shows it with its difference.
        let update = table_of(&mut engine);
        let view = update.pattern.expect("the table");
        let shown: Vec<_> = view
            .seams
            .iter()
            .filter(|s| s.kind == SeamKindView::Dart && s.sides[0].edge != s.sides[1].edge)
            .filter(|s| s.sides[0].piece == PieceId(0))
            .collect();
        let legs_shown: Vec<_> = shown
            .iter()
            .filter(|s| s.sides.map(|side| side.edge) == v[0])
            .collect();
        assert_eq!(legs_shown.len(), 1, "{what}: the legs on the table");
        assert_eq!(
            legs_shown[0].diff_mm.is_some(),
            matches!(seam.fit(), SeamFit::Off { .. }),
            "{what}: the difference on the table"
        );
        if size != GOLDEN_SIZE {
            continue;
        }

        // The wedge made a piece: the legs are seams with it, and no dart.
        let wedge = {
            // A point of the body inside the wedge: a third of the way from the middle
            // of the mouth to the apex, on the front of the body.
            let lines = &engine.document().lines;
            let node = |id: NodeId| {
                let at = lines.node(id).expect("a node");
                let body = &engine.scene().body;
                let surface = body.surface();
                body.surface_point(at)
                    .expect("on the body")
                    .position(surface.topo, surface.pos)
            };
            let first = lines.curve(legs[0]).expect("a leg").nodes.to_vec();
            let second = lines.curve(legs[1]).expect("a leg").nodes.to_vec();
            let mouth = (node(first[0]) + node(second[0])) * 0.5;
            let inside = mouth.lerp(node(first[1]), 1.0 / 3.0);
            let ray = mou_math::Ray::new(
                glam::Vec3A::new(inside.x, inside.y, 1000.0),
                glam::Vec3A::NEG_Z,
            );
            let hit = engine
                .scene()
                .body
                .raycast(&ray, f32::INFINITY)
                .expect("the front of the body");
            mou_core::scene::anchor(hit.point)
        };
        let _ = add_piece(&mut engine, "Cuneo", wedge);
        engine.update_graph();
        let parts = parts_of(&engine, &what);
        assert_eq!(parts.len(), 3, "{what}");
        let table = seam_table(&parts);
        assert_eq!(table.legs_of(0).count(), 0, "{what}: the wedge is a piece");
        let with_wedge = table
            .seams
            .iter()
            .filter(|s| s.kind == SeamKind::Join && s.sides.iter().any(|side| side.piece == 2))
            .count();
        assert_eq!(with_wedge, 2, "{what}: the legs are seams with the wedge");
    }
    println!("V skirt: legs up to {worst:.2} mm apart, off at {off} sizes of 9");
    // Drawn askew: at most sizes the legs are not as long as each other, and it shows.
    assert!(off >= 3, "{off} sizes with legs that differ");
}

/// A skirt in one piece: the waist and the hip line all the way round the body, and one
/// taut line between them down the left side.
fn tube_skirt() -> (Engine, CurveId) {
    let mut engine = engine_at_golden_size();
    let (_, waist) = lines::girth(&mut engine, RefLineKey::Waist, 12);
    let (_, hips) = lines::girth(&mut engine, RefLineKey::Hips, 12);
    // The nodes of the two rings nearest to the left side.
    let side_x = |engine: &Engine, nodes: &[NodeId]| {
        let lines = &engine.document().lines;
        let body = &engine.scene().body;
        let surface = body.surface();
        *nodes[..nodes.len() - 1]
            .iter()
            .max_by(|a, b| {
                let x = |id: &NodeId| {
                    body.surface_point(lines.node(*id).expect("a node"))
                        .expect("on the body")
                        .position(surface.topo, surface.pos)
                        .x
                };
                x(a).total_cmp(&x(b))
            })
            .expect("nodes")
    };
    let (top, bottom) = (side_x(&engine, &waist), side_x(&engine, &hips));
    let seam = taut(&mut engine, vec![top, bottom]);
    let seed = lines::torso_point(&engine, 930.0, 0.0);
    let _ = add_piece(&mut engine, "Gonna", seed);
    engine.update_graph();
    (engine, seam)
}

#[test]
fn a_skirt_in_one_piece_is_sewn_to_itself_and_has_a_cutting_line() {
    let mut ws = AllowanceWorkspace::new();
    for size in ALL_SIZES {
        let what = format!("tube skirt {size}");
        let (mut engine, line) = tube_skirt();
        at_size(&mut engine, size);
        let on_body = engine
            .scene()
            .curves
            .get(line)
            .expect("derived")
            .length_mm();
        let parts = parts_of(&engine, &what);
        let [piece] = parts.as_slice() else {
            panic!("{what}: {} pieces", parts.len());
        };
        // Waist, one edge of the seam, hips, the other edge: the two edges of the seam do
        // not meet along the rim.
        let edges: Vec<usize> = (0..piece.mesh.rim_arcs.len())
            .filter(|&e| piece.mesh.rim_arcs[e].kind == RimKind::Dart)
            .collect();
        assert_eq!(edges.len(), 2, "{what}: the two edges of the seam");
        assert!(edges.iter().all(|&e| !piece.mesh.is_dart_lip(e)), "{what}");
        let table = seam_table(&parts);
        assert_eq!(table.seams.len(), 1, "{what}");
        let seam = table.seams[0];
        assert_eq!(seam.kind, SeamKind::Join, "{what}");
        assert_eq!(seam.sides.map(|s| s.piece), [0, 0], "{what}");
        for len in seam.len_mm {
            assert!(
                (len - on_body).abs() < SIDES_MM,
                "{what}: {len} for {on_body}"
            );
        }
        assert_eq!(seam.fit(), SeamFit::Matched, "{what}");
        assert!(
            seam.diff_mm().abs() < SIDES_MM,
            "{what}: {}",
            seam.diff_mm()
        );

        // A cutting line, with the margins asked for on the seam: none (what the engine
        // asks for a lip today), 10 all round, 15 on the seam alone.
        let centre = centre_x(&piece.mesh, &piece.pos, &piece.outline);
        let count = piece.outline.edges.len();
        let mut areas = Vec::new();
        for (all, on_seam) in [(10.0, 0.0), (10.0, 10.0), (0.0, 15.0)] {
            let widths: Vec<f64> = (0..count)
                .map(|e| if edges.contains(&e) { on_seam } else { all })
                .collect();
            let allowances = Allowances {
                widths: &widths,
                centre_x: centre,
                centre: &[],
            };
            let mut cut = CutLine::new();
            assert_eq!(
                cut_line(&piece.outline, allowances, &mut ws, &mut cut),
                Ok(()),
                "{what}: margins {all} and {on_seam}"
            );
            assert_eq!(cut.darts.len(), 0, "{what}: no cap");
            areas.push(-cut.signed_area());
        }
        // The margin of the seam is there: 10 mm more on two edges of its length.
        let more = areas[1] - areas[0];
        assert!(
            (more - 2.0 * 10.0 * on_body).abs() < 0.1 * more,
            "{what}: {more} mm² for two margins of 10 on {on_body} mm"
        );

        // On the table of the engine the piece has a cutting line too.
        let update = table_of(&mut engine);
        let view = update.pattern.expect("the table");
        assert_eq!(view.pieces.len(), 1, "{what}");
        assert_eq!(view.pieces[0].refused, None, "{what}: refused");
        assert!(view.pieces[0].cut_line.count > 3, "{what}: no cutting line");
        assert_eq!(view.seams.len(), 1, "{what}");
        println!(
            "{what}: seam {:.2} and {:.2} mm, on the body {on_body:.2}; {} points of outline",
            seam.len_mm[0],
            seam.len_mm[1],
            piece.outline.points.len() - 1
        );
    }
}

/// The cut line of piece `id` as the scene has it, against the one made by hand from its
/// lengthened outline with the margins the table shows and the legs of its V darts: the same
/// bytes. Returns the legs.
fn same_cut_as_shown(
    engine: &Engine,
    view: &PatternView,
    id: PieceId,
    what: &str,
) -> Vec<[u32; 2]> {
    let scene = &engine.scene().pattern;
    let k = scene
        .seam_pieces()
        .position(|p| p == id)
        .expect("a piece of the seams");
    let legs: Vec<[u32; 2]> = scene.seams().legs_of(k).collect();
    let piece = view
        .pieces
        .iter()
        .find(|p| p.id == id)
        .expect("on the table");
    let mesh = scene.mesh(id).expect("a mesh");
    let body = &engine.scene().body;
    let mut pos = Vec::new();
    mesh.positions(body.topology(), body.positions(), &mut pos);
    let widths: Vec<f64> = piece.edges.iter().map(|e| e.allowance_mm).collect();
    let allowances = Allowances {
        widths: &widths,
        centre_x: centre_x(mesh, &pos, scene.outline(id).expect("an outline")),
        centre: &[],
    };
    let hemmed = scene.hemmed(id).expect("on the table");
    // What is shown as sewn to another piece is cut as a seam (D154).
    let free: Vec<bool> = piece
        .edges
        .iter()
        .map(|e| !matches!(e.kind, PatternEdgeKind::Seam | PatternEdgeKind::CentreSeam))
        .collect();
    let mut cut = CutLine::new();
    let mut ws = AllowanceWorkspace::new();
    assert_eq!(
        cut_line_with(
            hemmed,
            allowances,
            Sewing {
                legs: &legs,
                free: &free
            },
            &mut ws,
            &mut cut
        ),
        Ok(()),
        "{what}"
    );
    let shown = scene.cut_line(id).expect("a cut line");
    assert_eq!(&cut, shown, "{what}: the cut line of the margins shown");
    legs
}

/// The warnings of the print, the same in the preview and in the export, and the PDF.
fn print(engine: &mut Engine, what: &str) -> Vec<PrintWarning> {
    engine.submit(Command::PreviewPrint {
        paper: Some(Paper::A4),
        sizes: Box::default(),
    });
    engine.process();
    let pages = engine
        .scene()
        .pattern
        .view()
        .pages
        .clone()
        .expect("the preview");
    assert_eq!(pages.blocked, None, "{what}: printable");
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let json = engine.write_update_json().expect("an update").to_owned();
    let update: UiUpdate = serde_json::from_str(&json).expect("an update");
    let ready = update.events.iter().find_map(|e| match e {
        Event::ExportReady {
            bytes, warnings, ..
        } => Some((*bytes, warnings.clone())),
        _ => None,
    });
    let (bytes, warnings) = ready.unwrap_or_else(|| panic!("{what}: printed: {:?}", update.events));
    let pdf = engine.take_export();
    assert_eq!(pdf.len(), bytes as usize, "{what}");
    assert!(pdf.starts_with(b"%PDF-"), "{what}: a PDF");
    assert_eq!(warnings, pages.warnings, "{what}: the export says the same");
    warnings
}

/// What the user sees of the V and of the tube on the table, in the preview and in the PDF.
#[test]
#[allow(clippy::too_many_lines)]
fn what_the_user_sees_of_a_v_and_of_a_tube() {
    let mut off = 0;
    for size in CHECK_SIZES {
        // The V: its legs are a dart.
        let what = format!("V skirt {size}");
        let (mut engine, lines) = skirt_with_a_v();
        at_size(&mut engine, size);
        let view = table_of(&mut engine).pattern.expect("the table");
        let front = PieceId(0);
        let legs = same_cut_as_shown(&engine, &view, front, &what);
        let [[enter, leave]] = legs[..] else {
            panic!("{what}: legs {legs:?}");
        };
        let piece = &view.pieces[0];
        assert_eq!(piece.id, front);
        assert_eq!(piece.refused, None, "{what}");
        for k in [enter, leave] {
            let e = &piece.edges[k as usize];
            assert!(lines.contains(&e.curve), "{what}: a leg");
            assert_eq!(e.kind, PatternEdgeKind::Dart, "{what}: a leg is a dart");
            assert_eq!(
                (e.allowance_mm, e.drop_mm, e.hem),
                (0.0, 0.0, false),
                "{what}"
            );
        }
        // The stem between the legs, if any, is a dart too; every other edge has the
        // margin of the document (the hem of the recipe has its own).
        let count = piece.edges.len();
        let mut k = (enter as usize + 1) % count;
        while k != leave as usize {
            assert_eq!(
                piece.edges[k].kind,
                PatternEdgeKind::Dart,
                "{what}: the stem"
            );
            k = (k + 1) % count;
        }
        for e in &piece.edges {
            if e.kind != PatternEdgeKind::Dart {
                let edge = EdgeKey {
                    piece: front,
                    curve: e.curve,
                };
                let mm = engine.document().edges.allowance(edge);
                assert_eq!(e.allowance_mm, mm, "{what}");
            }
        }
        // Under a cap, the notches of the legs across them.
        let scene = &engine.scene().pattern;
        let cut = scene.cut_line(front).expect("a cut line");
        let caps = cut.darts.len();
        assert!(
            cut.darts.iter().any(|cap| cap.edges == [enter, leave]),
            "{what}: the cap of the V"
        );
        let seam = view
            .seams
            .iter()
            .find(|s| {
                s.sides.map(|side| (side.piece, side.edge)) == [(front, enter), (front, leave)]
            })
            .unwrap_or_else(|| panic!("{what}: the seam of the legs"));
        assert_eq!(seam.kind, SeamKindView::Dart, "{what}");
        let k = scene.seam_pieces().position(|p| p == front).expect("sewn");
        let notches = scene.seams().notches_of(k);
        let marks = scene.notches(front).expect("notches");
        assert_eq!(marks.len(), notches.len(), "{what}");
        assert_eq!(piece.notches.count as usize, 2 * marks.len(), "{what}");
        let on_legs: Vec<_> = marks
            .iter()
            .filter(|m| notches[m.notch as usize].seam == seam.label)
            .collect();
        assert_eq!(on_legs.len(), 2, "{what}: a pair of notches on the legs");
        assert!(
            on_legs.iter().all(|m| m.kind == NotchMarkKind::Mark),
            "{what}"
        );
        // The print says when the legs differ, and prints.
        let warned = print(&mut engine, &what).into_iter().any(|w| {
            matches!(w, PrintWarning::SeamOff { label, pieces, diff_mm }
                if label == seam.label && pieces == [front, front] && Some(diff_mm) == seam.diff_mm)
        });
        assert_eq!(warned, seam.diff_mm.is_some(), "{what}: seamOff");
        off += usize::from(warned);
        println!(
            "{what}: legs {enter} and {leave}, seam {} {:?}, {} caps",
            letters(seam.label),
            seam.diff_mm,
            caps
        );

        // The tube: its two edges along the side are a seam, with their margin.
        let what = format!("tube skirt {size}");
        let (mut engine, line) = tube_skirt();
        at_size(&mut engine, size);
        let mut view = table_of(&mut engine).pattern.expect("the table");
        let tube = view.pieces[0].id;
        for margin in [None, Some(15.0)] {
            if let Some(mm) = margin {
                engine
                    .apply_line_edit(
                        Edit::SetEdgeAllowance {
                            edge: EdgeKey {
                                piece: tube,
                                curve: line,
                            },
                            mm: Some(mm),
                        },
                        None,
                        EditLabel::SetAllowance,
                    )
                    .expect("a margin");
                view = table_of(&mut engine).pattern.expect("the table");
            }
            let mm = margin.unwrap_or(DEFAULT_ALLOWANCE_MM);
            let legs = same_cut_as_shown(&engine, &view, tube, &what);
            assert!(legs.is_empty(), "{what}");
            let piece = &view.pieces[0];
            assert_eq!(piece.refused, None, "{what}");
            let sides: Vec<usize> = (0..piece.edges.len())
                .filter(|&k| piece.edges[k].curve == line)
                .collect();
            assert_eq!(sides.len(), 2, "{what}: the two edges of the line");
            for &k in &sides {
                let e = &piece.edges[k];
                assert_eq!(e.kind, PatternEdgeKind::Seam, "{what}: a seam");
                assert_eq!(e.allowance_mm, mm, "{what}: the margin of the edge");
            }
            assert!(piece.edges.iter().all(|e| e.kind != PatternEdgeKind::Dart));
            let scene = &engine.scene().pattern;
            assert!(
                scene.cut_line(tube).expect("cut").darts.is_empty(),
                "{what}"
            );
            assert_eq!(view.seams.len(), 1, "{what}");
            let seam = &view.seams[0];
            assert_eq!(seam.kind, SeamKindView::Join, "{what}");
            assert_eq!(seam.sides.map(|s| s.piece), [tube, tube], "{what}");
            assert_eq!(seam.diff_mm, None, "{what}");
            // The notches of the seam are snipped into its margin.
            let notches = scene.seams().notches_of(0);
            let marks = scene.notches(tube).expect("notches");
            assert!(!notches.is_empty(), "{what}: notches on the seam");
            assert_eq!(marks.len(), notches.len(), "{what}");
            assert!(
                marks.iter().all(|m| m.kind == NotchMarkKind::Snip),
                "{what}"
            );
            let warnings = print(&mut engine, &what);
            assert!(
                !warnings
                    .iter()
                    .any(|w| matches!(w, PrintWarning::SeamOff { .. })),
                "{what}: {warnings:?}"
            );
        }
    }
    println!("V skirt: legs off at {off} sizes of {}", CHECK_SIZES.len());
}

/// The bodice of the review (`build_bodice_vwaist(0.5, 0.12, 90)` of its probe): the waist
/// dart of the front drawn as a wide V, lines 7 and 8, from 38% and 62% of the front waist to
/// 90 mm towards the bust point. Size 44.
const V_WAIST_BODICE: &str = include_str!("data/v_waist_bodice.json");

/// The two legs of the V of [`V_WAIST_BODICE`].
const V_WAIST_LEGS: [CurveId; 2] = [CurveId(7), CurveId(8)];

/// `json` opened at `size`, every curve on its exact path.
fn opened_at(json: &str, size: u32) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    engine.process();
    apply_size(&mut engine, size, 50);
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
    engine
}

/// What [`sewn`] says of a table.
type Sewn = (Vec<(SeamKind, [(u32, u32); 2])>, Vec<[u32; 2]>);

/// The seams of a table as what is sewn to what, and the legs of every piece.
fn sewn(table: &SeamTable, pieces: usize) -> Sewn {
    let seams = table
        .seams
        .iter()
        .map(|s| (s.kind, s.sides.map(|side| (side.piece, side.edge))))
        .collect();
    let legs = (0..pieces).flat_map(|k| table.legs_of(k)).collect();
    (seams, legs)
}

/// The drops of the sweep, mm: every half millimetre to 120, then every 20 to the longest.
fn drops() -> impl Iterator<Item = f64> {
    let fine = (0..=240).map(|k| f64::from(k) * 0.5);
    let coarse = (7..=75).map(|k| f64::from(k) * 20.0);
    fine.chain(coarse)
}

/// N2 at the level of the pieces: the legs of the V are found on the outline before the
/// hems, so a hem on the line of a leg, of any length, changes no seam and no leg. With the
/// lengthened outline as the base, which is what the rule read before, the same sweep
/// changes them: the test bites.
#[test]
fn the_rule_of_the_v_does_not_read_the_hems() {
    assert!(drops().any(|mm| mm == HEM_DROP_MAX_MM));
    let size = 54;
    let engine = opened_at(V_WAIST_BODICE, size);
    let parts = parts_of(&engine, "V waist bodice");
    let regions: Vec<u32> = parts.iter().map(|part| part.region).collect();
    let before = sewn(&seam_table(&parts), parts.len());
    let front = &parts[0];
    let (mut free, mut hems) = (Vec::new(), Vec::new());
    free_edges(&front.outline, &regions, &mut free);
    hem_edges(&front.outline, &free, &mut hems);
    let legs: Vec<usize> = (0..front.outline.edges.len())
        .filter(|&e| V_WAIST_LEGS.contains(&CurveId(front.outline.edges[e].curve)))
        .collect();
    let [enter, leave] = legs[..] else {
        panic!("the two legs: {legs:?}");
    };
    let mouth = front.outline.edge_points(enter)[0]
        .distance(*front.outline.edge_points(leave).last().expect("a leg"));
    let reach = [enter, leave].map(|e| front.outline.edges[e].len_mm);
    println!(
        "V waist bodice {size}: mouth {mouth:.2} mm, legs {:.2} and {:.2} mm, hems {:?}, \
         legs found {:?}",
        reach[0],
        reach[1],
        [hems[enter], hems[leave]],
        before.1
    );
    // The case of the review: wider than its legs are long, by little, and one leg a hem.
    assert!(
        before.1.is_empty(),
        "at the limit, on the side of the opening"
    );
    assert!(
        mouth < 1.25 * f64::midpoint(reach[0], reach[1]),
        "near the limit"
    );
    assert!(hems[enter] || hems[leave], "a leg that faces down");

    let mut ws = HemWorkspace::new();
    let mut long = PatternPiece::new();
    let (mut moved, mut flipped) = (0, 0);
    for leg in [enter, leave].into_iter().filter(|&e| hems[e]) {
        let curve = front.outline.edges[leg].curve;
        for mm in drops() {
            copy_piece(&front.outline, &mut long);
            if drop_hem(&mut long, &free, curve, mm, &mut ws).is_err() {
                continue;
            }
            moved += usize::from(long != front.outline);
            let table_with = |base: &PatternPiece| {
                let inputs: Vec<SeamInput<'_>> = parts
                    .iter()
                    .enumerate()
                    .map(|(k, part)| SeamInput {
                        id: part.id,
                        region: part.region,
                        mesh: &part.mesh,
                        outline: if k == 0 { &long } else { &part.outline },
                        base: if k == 0 { base } else { &part.outline },
                        centre: &[],
                        fullness: &[],
                    })
                    .collect();
                let mut table = SeamTable::new();
                seams(&inputs, &mut table);
                table
            };
            let table = table_with(&front.outline);
            assert_eq!(
                sewn(&table, parts.len()),
                before,
                "line {curve} lengthened by {mm} mm"
            );
            // What is printed is the lengthened outline.
            for seam in &table.seams {
                for (side, len) in seam.sides.iter().zip(seam.len_mm) {
                    if side.piece == 0 {
                        assert_eq!(len, long.edges[side.edge as usize].len_mm);
                    }
                }
            }
            // As it was: the rule on the lengthened outline.
            flipped += usize::from(sewn(&table_with(&long), parts.len()) != before);
        }
    }
    println!(
        "V waist bodice {size}: {moved} lengthened outlines, {flipped} of them a dart on their own outline"
    );
    assert!(moved >= 240, "{moved} lengthened outlines");
    assert!(flipped > 0, "the lengthened outline never changes the rule");
}

/// N2 on the table: the hem dragged along the line of the leg that faces down, every half
/// millimetre from 0 to 120 mm, changes the kind of no edge and no seam; at 40 and at 100 mm
/// (the two drops of the review) and at the longest the table is that of a new engine.
#[test]
fn a_hem_on_the_leg_of_a_wide_v_changes_no_kind() {
    let mut engine = opened_at(V_WAIST_BODICE, 54);
    let view = table_of(&mut engine).pattern.expect("the table");
    let kinds = |view: &PatternView| {
        let edges: Vec<Vec<_>> = view
            .pieces
            .iter()
            .map(|p| p.edges.iter().map(|e| (e.curve, e.kind, e.hem)).collect())
            .collect();
        let seams: Vec<_> = view
            .seams
            .iter()
            .map(|s| (s.label, s.kind, s.sides.map(|side| (side.piece, side.edge))))
            .collect();
        (edges, seams)
    };
    let before = kinds(&view);
    let leg = view.pieces[0]
        .edges
        .iter()
        .find(|e| e.hem && V_WAIST_LEGS.contains(&e.curve))
        .map(|e| e.curve)
        .expect("a leg that is a hem");
    let mut lengthened = 0;
    for mm in drops().chain([100.0, 40.0]) {
        engine.submit(Command::Edit {
            edit: Edit::SetCurveDrop { curve: leg, mm },
            gesture: Some(GestureId(70)),
        });
        let tables = engine.scene().pattern.seam_tables();
        let view = table_of(&mut engine).pattern.expect("the table");
        assert_eq!(kinds(&view), before, "{mm} mm on line {}", leg.0);
        let piece = &view.pieces[0];
        let edge = piece
            .edges
            .iter()
            .find(|e| e.curve == leg)
            .expect("the leg");
        lengthened += usize::from(
            piece.refused.is_none() && edge.drop_mm.to_bits() == mm.to_bits() && mm > 0.0,
        );
        if [40.0, 100.0, HEM_DROP_MAX_MM].contains(&mm) {
            println!(
                "V waist bodice 54: {mm} mm on line {}: {} seam tables, refused {:?}",
                leg.0,
                engine.scene().pattern.seam_tables() - tables,
                piece.refused
            );
            let json = serde_json::to_string(engine.document()).expect("a document");
            let mut fresh = Engine::new();
            fresh.submit(Command::LoadDocument { json });
            let mut fresh_view = table_of(&mut fresh).pattern.expect("the table");
            fresh_view.revision = view.revision;
            assert_eq!(view, fresh_view, "{mm} mm: the table of a new engine");
        }
    }
    assert!(lengthened >= 240, "{lengthened} drops taken");
}

/// The bodice of `hem_incremental.rs`: its waist dart drawn as a V on the hem, lines 7 and
/// 8 from nodes 8 and 9 of the waist to node 10; the waist lengthened by 100 mm.
const V_BODICE: &str = include_str!("data/v_bodice.json");

/// Takes the lines `legs` away and draws the V again through `nodes` (mouth, apex,
/// mouth): with one line, or with two drawn the same way. Returns the new lines.
fn redraw_v(
    engine: &mut Engine,
    legs: [CurveId; 2],
    nodes: [NodeId; 3],
    one: bool,
) -> Vec<CurveId> {
    for id in legs {
        apply(engine, Edit::RemoveCurve { id }, EditLabel::DeleteLine);
    }
    let lines = if one {
        vec![taut(engine, nodes.to_vec())]
    } else {
        vec![
            taut(engine, nodes[..2].to_vec()),
            taut(engine, nodes[1..].to_vec()),
        ]
    };
    engine.update_graph();
    lines
}

/// The skirt of the recipe with a V on the front waist (see [`skirt_with_a_v`]), or the
/// bodice with a V on its hem, at `size`; the V drawn with one line or with two.
fn garment_with_a_v(on_hem: bool, one: bool, size: u32) -> (Engine, Vec<CurveId>) {
    let (mut engine, lines) = if on_hem {
        let mut engine = opened_at(V_BODICE, size);
        let nodes = [8, 10, 9].map(NodeId);
        let lines = redraw_v(&mut engine, [CurveId(7), CurveId(8)], nodes, one);
        (engine, lines)
    } else {
        let mut engine = engine_at_golden_size();
        let feet = [0.45, 0.55].map(|at| WaistDart { at, mm: 120.0 });
        build_skirt_with(&mut engine, &feet, SKIRT_BACK_DARTS);
        let ids = engine.document().lines.curve_ids().to_vec();
        let legs = [ids[5], ids[6]];
        let nodes_of = |id: CurveId| {
            let lines = &engine.document().lines;
            lines.curve(id).expect("a dart").nodes.to_vec()
        };
        let nodes = [
            nodes_of(legs[0])[0],
            nodes_of(legs[0])[1],
            nodes_of(legs[1])[0],
        ];
        let lines = redraw_v(&mut engine, legs, nodes, one);
        at_size(&mut engine, size);
        (engine, lines)
    };
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
    (engine, lines)
}

/// The V of one line through three nodes against the same V of two lines, on the waist
/// and on the hem, at the three sizes: at the level of the pieces and on the table.
#[test]
#[allow(clippy::too_many_lines)]
fn a_v_of_one_line_through_three_nodes_is_the_dart_of_two_lines() {
    let mut ws = AllowanceWorkspace::new();
    for on_hem in [false, true] {
        for size in CHECK_SIZES {
            let what = format!(
                "V of one line on the {} {size}",
                if on_hem { "hem" } else { "waist" }
            );
            let (mut one, line) = garment_with_a_v(on_hem, true, size);
            let (mut two, _) = garment_with_a_v(on_hem, false, size);
            assert_eq!(line.len(), 1);

            // The pieces: the same mesh, the same outline, the same seams.
            let (parts, twin) = (parts_of(&one, &what), parts_of(&two, &what));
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
            // The two legs are one arc of the cut, divided at the node of the apex.
            let arcs = [enter, leave].map(|e| front.outline.edges[e as usize].arc);
            assert_eq!(arcs[0], arcs[1], "{what}: one arc");
            assert_eq!(
                (enter + 1) as usize % front.outline.edges.len(),
                leave as usize
            );
            // One seam of kind dart, with its letter, as long on paper as the line is on
            // the body from each mouth to the apex.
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
            let on_body = one
                .scene()
                .curves
                .get(line[0])
                .expect("derived")
                .length_mm();
            assert!(
                (seam.len_mm[0] + seam.len_mm[1] - on_body).abs() < 2.0 * SIDES_MM,
                "{what}: legs {:?} for a line of {on_body} mm",
                seam.len_mm
            );
            // A pair of notches at the same fraction from the mouth, those of the twin.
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
            let cut_of = |part: &Part, ws: &mut AllowanceWorkspace| {
                let widths = vec![10.0; part.outline.edges.len()];
                let allowances = Allowances {
                    widths: &widths,
                    centre_x: centre_x(&part.mesh, &part.pos, &part.outline),
                    centre: &[],
                };
                let mut cut = CutLine::new();
                assert_eq!(
                    cut_line_with(
                        &part.outline,
                        allowances,
                        Sewing {
                            legs: &legs,
                            free: &[]
                        },
                        ws,
                        &mut cut
                    ),
                    Ok(()),
                    "{what}"
                );
                cut
            };
            let cut = cut_of(front, &mut ws);
            assert_eq!(cut.darts.len(), 1, "{what}: a cap");
            assert_eq!(cut.darts[0].edges, [enter, leave], "{what}");
            assert_eq!(cut, cut_of(front_two, &mut ws), "{what}: the cutting line");
            println!(
                "{what}: seam {} of legs {:.2} and {:.2} mm ({:?}), mouth {:.1} mm, {} notches",
                letters(seam.label),
                seam.len_mm[0],
                seam.len_mm[1],
                seam.fit(),
                front.outline.edge_points(enter as usize)[0].distance(
                    *front
                        .outline
                        .edge_points(leave as usize)
                        .last()
                        .expect("a leg")
                ),
                pair.len()
            );

            // On the table (the bodice with its hem 100 mm longer): the legs are edges of
            // kind dart without margin under a cap, one seam of kind dart; the cutting
            // line shown is that of the twin.
            let view = table_of(&mut one).pattern.expect("the table");
            let view_two = table_of(&mut two).pattern.expect("the table");
            let id = PieceId(0);
            assert_eq!(same_cut_as_shown(&one, &view, id, &what), legs, "{what}");
            let piece = &view.pieces[0];
            assert_eq!((piece.id, piece.refused), (id, None), "{what}");
            for k in [enter, leave] {
                let e = &piece.edges[k as usize];
                assert_eq!(e.kind, PatternEdgeKind::Dart, "{what}: a leg is a dart");
                assert_eq!(
                    (e.allowance_mm, e.drop_mm, e.hem),
                    (0.0, 0.0, false),
                    "{what}"
                );
            }
            let shown: Vec<_> = view
                .seams
                .iter()
                .filter(|s| {
                    s.sides.map(|side| (side.piece, side.edge)) == [(id, enter), (id, leave)]
                })
                .collect();
            assert_eq!(shown.len(), 1, "{what}: the seam of the legs");
            assert_eq!(
                (shown[0].kind, shown[0].label),
                (SeamKindView::Dart, seam.label)
            );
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
            assert_eq!(
                seams_of(&view),
                seams_of(&view_two),
                "{what}: the seams shown"
            );
            let (scene, scene_two) = (&one.scene().pattern, &two.scene().pattern);
            let shown = scene.cut_line(id).expect("a cut line");
            assert!(
                shown.darts.iter().any(|cap| cap.edges == [enter, leave]),
                "{what}: the cap of the V"
            );
            assert_eq!(
                scene.hemmed(id).map(|piece| &piece.points),
                scene_two.hemmed(id).map(|piece| &piece.points),
                "{what}: the outline shown"
            );
            assert_eq!(
                Some(shown),
                scene_two.cut_line(id),
                "{what}: the cutting line shown"
            );
            let warnings = print(&mut one, &what);
            let off = warnings
                .iter()
                .any(|w| matches!(w, PrintWarning::SeamOff { label, .. } if *label == seam.label));
            assert_eq!(
                off,
                matches!(seam.fit(), SeamFit::Off { .. }),
                "{what}: seamOff"
            );
        }
    }
}
