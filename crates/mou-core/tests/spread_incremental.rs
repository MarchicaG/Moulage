//! The opening of an edge on the table (M3-T24, D51): the node "open" of the finish, after the
//! hem and before the seams, as the engine has it.
//!
//! An opening is a value of its line: the edit of a hem writes every piece with a hem along
//! it, in one undo step, and a line is opened on every piece that has an opening along it or
//! on none (rule 3 of the plan M3). Opening never flattens again; the seams compare the sides
//! as sewn; a gathered edge says from how long to how long. And, the rule the review of stage
//! B asked for first (M3-b-1, "Per la tappa C", 1): openings, hems, sizes, undo and the cases
//! of N1 mixed give, at every check, the table, the geometry and the bytes of the PDF of a new
//! engine with the same document; no update makes more than two seam tables.
//!
//! The fan of a hem (D59): one value of the line in degrees, the ratio of each piece derived
//! at each size; it hides a ratio of the same hem, unless "Arriccia" is on, where the ratio
//! holds and the fan is ignored; mixed with the rest it is that of a new engine too, and at a
//! fixed fan every piece of the circle skirt keeps it from size 38 to 54.
//!
//! The ease of the garment (M3-T31a) is a step of the sequences too: a new working surface,
//! as a new size. These tests run twice (M3-T31): with the probe of `test-util`
//! (`set_probe_ease`, an offset along the normals) and with the true ease.

// The ratios are compared to the bit: the view carries those of the document.
#![allow(clippy::float_cmp)]

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

// Also a module of `make_golden`, which keeps it private.
#[allow(clippy::duplicate_mod)]
#[path = "common/lines.rs"]
mod lines;

#[allow(dead_code)]
#[path = "common/garments.rs"]
mod garments;

use mou_core::{
    Anchor, Command, Copies, CurveId, EdgeKey, Edit, EditLabel, Engine, GestureId, Mode, NodeId,
    Paper, PatternEdgeKind, PatternEdgeView, PatternRefusal, PatternView, PieceId, SeamKind,
    SpreadAsk,
};

const SKIRT: &str = include_str!("../../../tests/golden/gonna/project.json");
const BODICE: &str = include_str!("../../../tests/golden/corpetto/project.json");
const V_BODICE: &str = include_str!("data/v_bodice.json");
const BODICE_OVER_GORES: &str = include_str!("data/bodice_over_gores.json");
const FOLDED_SKIRT: &str = include_str!("../../../tests/golden/gonna-piega/project.json");
const FOLDED_BODICE: &str = include_str!("../../../tests/golden/corpetto-piega/project.json");

/// The ease of the garment, as the slider sends it.
fn ease(mm: f32) -> Edit {
    Edit::SetEase { mm }
}

/// Frames until no curve is stale and no piece waits for its flattening, then one more.
fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
}

/// `json` opened, in the pattern mode, settled.
fn opened(json: &str) -> Engine {
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

/// The table, its geometry and the bytes of the A4 PDF (empty if it cannot be printed).
fn table(engine: &mut Engine) -> (PatternView, Vec<f32>, Vec<u8>) {
    settle(engine);
    let view = engine.scene().pattern.view().clone();
    let geometry = engine.pattern_geometry().to_vec();
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    (view, geometry, engine.take_export())
}

/// The table of `engine` is the one a new engine computes for its document.
fn assert_as_new(engine: &mut Engine, what: &str) {
    let json = serde_json::to_string(engine.document()).expect("a document serializes");
    let (view, geometry, pdf) = table(engine);
    let (mut fresh_view, fresh_geometry, fresh_pdf) = table(&mut opened(&json));
    fresh_view.revision = view.revision;
    assert_eq!(view, fresh_view, "{what}: the view");
    assert!(geometry == fresh_geometry, "{what}: the geometry");
    assert!(pdf == fresh_pdf, "{what}: the bytes of the PDF");
}

/// One edit in a gesture of its own, as the UI sends it, and the frames until settled; the
/// most seam tables one update made.
fn edit(engine: &mut Engine, edit: Edit, gesture: u32) -> u64 {
    engine.submit(Command::Edit {
        edit,
        gesture: Some(GestureId(gesture)),
    });
    engine.submit(Command::EndGesture {
        gesture: GestureId(gesture),
    });
    settle_counting(engine)
}

/// Frames until settled, as [`settle`]; the most seam tables one update made.
fn settle_counting(engine: &mut Engine) -> u64 {
    let mut most = 0;
    let mut frame = |engine: &mut Engine| {
        let before = engine.scene().pattern.seam_tables();
        engine.process();
        most = most.max(engine.scene().pattern.seam_tables() - before);
    };
    frame(engine);
    let mut frames = 0;
    while engine.curves_pending() > 0 || engine.pattern_pending() > 0 {
        frame(engine);
        frames += 1;
        assert!(frames < 100_000, "the pattern never settles");
    }
    frame(engine);
    most
}

fn spread_edit(piece: PieceId, curve: CurveId, ratio: Option<f64>) -> Edit {
    Edit::SetEdgeSpread {
        edge: EdgeKey { piece, curve },
        ratio,
    }
}

/// The line of the hems of the table: one, on every piece that has a hem.
fn hem_curve(view: &PatternView) -> CurveId {
    let mut curves = view
        .pieces
        .iter()
        .flat_map(|p| p.edges.iter().filter(|e| e.hem).map(|e| e.curve));
    let curve = curves.next().expect("a hem");
    assert!(curves.all(|c| c == curve), "one hem line");
    curve
}

/// The pieces of the table with a hem along `curve`.
fn hem_pieces(view: &PatternView, curve: CurveId) -> Vec<PieceId> {
    view.pieces
        .iter()
        .filter(|p| p.edges.iter().any(|e| e.hem && e.curve == curve))
        .map(|p| p.id)
        .collect()
}

/// Every piece of the table that has an opening of the document along `curve` is opened by
/// it, or none is and all say which piece refuses it: `true` if opened.
fn all_or_nothing(engine: &Engine, curve: CurveId, what: &str) -> bool {
    let view = engine.scene().pattern.view();
    let edges = &engine.document().edges;
    let mut opened = Vec::new();
    for piece in &view.pieces {
        let ratio = edges.spread(EdgeKey {
            piece: piece.id,
            curve,
        });
        if ratio <= 1.0 {
            continue;
        }
        let along: Vec<_> = piece
            .edges
            .iter()
            .filter(|e| {
                e.curve == curve && matches!(e.kind, PatternEdgeKind::Free | PatternEdgeKind::Seam)
            })
            .collect();
        if along.is_empty() {
            continue;
        }
        let open = along.iter().all(|e| e.spread == ratio && e.turn_deg != 0.0);
        let closed = along.iter().all(|e| e.spread == 1.0 && e.turn_deg == 0.0);
        assert!(open || closed, "{what}: {:?} opened in part", piece.id);
        if closed {
            assert!(
                matches!(
                    piece.refused,
                    Some(PatternRefusal::SpreadRefused { curve: c, .. }) if c == curve
                ),
                "{what}: {:?} not opened, and says nothing: {:?}",
                piece.id,
                piece.refused
            );
        } else {
            assert!(
                !matches!(
                    piece.refused,
                    Some(PatternRefusal::SpreadRefused { curve: c, .. }) if c == curve
                ),
                "{what}: {:?} opened and refused",
                piece.id
            );
        }
        opened.push(open);
    }
    assert!(!opened.is_empty(), "{what}: nothing to open");
    assert!(
        opened.iter().all(|&o| o == opened[0]),
        "{what}: the line opened on some pieces only: {opened:?}"
    );
    opened[0]
}

/// Opens by `ratio` every line of a free stretch of the first piece of the table (a hem on
/// all its pieces), one gesture each from `gesture`; how many lines are opened.
fn open_free_lines(engine: &mut Engine, ratio: f64, gesture: u32) -> usize {
    let view = engine.scene().pattern.view().clone();
    let piece = &view.pieces[0];
    let mut lines: Vec<CurveId> = piece
        .edges
        .iter()
        .filter(|e| e.kind == PatternEdgeKind::Free)
        .map(|e| e.curve)
        .collect();
    lines.sort_unstable();
    lines.dedup();
    let mut opened = 0;
    for (k, &curve) in lines.iter().enumerate() {
        let most = edit(
            engine,
            spread_edit(piece.id, curve, Some(ratio)),
            gesture + u32::try_from(k).expect("few lines"),
        );
        assert!(most <= 2, "{most} seam tables in an update");
        let open = all_or_nothing(engine, curve, &format!("line {} ×{ratio}", curve.0));
        println!("{:?}, line {}: opened {open}", piece.id, curve.0);
        opened += usize::from(open);
    }
    opened
}

/// The skirt of `tests/golden/`: its hem opened by 1.5 on both pieces with one edit, one undo
/// step, nothing flattened; the hems 1.5 times as long, every other stretch as long as it was;
/// the seams matched; undone, the table it had to the bit.
#[test]
fn an_opened_hem_is_a_value_of_its_line() {
    let mut engine = opened(SKIRT);
    let (before, before_geometry, before_pdf) = table(&mut engine);
    let hem = hem_curve(&before);
    let pieces = hem_pieces(&before, hem);
    assert_eq!(pieces.len(), 2, "front and back");
    let flattens = engine.scene().pattern.flattens();
    let steps = engine.history().undo_steps();
    let most = edit(&mut engine, spread_edit(pieces[0], hem, Some(1.5)), 1);
    assert!(most <= 2, "{most} seam tables in an update");
    assert_eq!(engine.history().undo_steps(), steps + 1, "one step");
    assert_eq!(engine.history().undo_label(), Some(EditLabel::SetSpread));
    for &piece in &pieces {
        let edge = EdgeKey { piece, curve: hem };
        assert_eq!(engine.document().edges.spread(edge), 1.5, "{piece:?}");
    }
    assert_eq!(
        engine.scene().pattern.flattens(),
        flattens,
        "nothing flattened"
    );
    assert!(
        all_or_nothing(&engine, hem, "1.5"),
        "the skirt opens by 1.5"
    );
    let view = engine.scene().pattern.view().clone();
    for (was, now) in before.pieces.iter().zip(&view.pieces) {
        assert_eq!(was.edges.len(), now.edges.len());
        for (a, b) in was.edges.iter().zip(&now.edges) {
            if b.spread > 1.0 {
                assert!(
                    (b.len_mm - 1.5 * a.len_mm).abs() < 0.01,
                    "{:?}: the hem {} → {}",
                    now.id,
                    a.len_mm,
                    b.len_mm
                );
                assert!(b.turn_deg > 0.0 && b.gather.is_none(), "{b:?}");
            } else {
                assert_eq!(
                    a.len_mm.to_bits(),
                    b.len_mm.to_bits(),
                    "{:?}: {b:?}",
                    now.id
                );
                assert_eq!((b.turn_deg, b.gather), (0.0, None));
            }
        }
    }
    for seam in &view.seams {
        assert_eq!(seam.diff_mm, None, "seam {}", seam.label);
    }
    assert_as_new(&mut engine, "the hem opened by 1.5");

    // A flare left as it is ("Arriccia" off), then gathered back to the length on the body.
    let front = pieces[0];
    edit(
        &mut engine,
        Edit::SetEdgeGathered {
            edge: EdgeKey {
                piece: front,
                curve: hem,
            },
            on: true,
        },
        2,
    );
    let view = engine.scene().pattern.view();
    let shown = view
        .pieces
        .iter()
        .find(|p| p.id == front)
        .expect("the front");
    let was = before
        .pieces
        .iter()
        .find(|p| p.id == front)
        .expect("the front");
    for (a, b) in was.edges.iter().zip(&shown.edges).filter(|(_, b)| b.hem) {
        let gather = b.gather.expect("gathered");
        assert_eq!(gather.from_mm.to_bits(), b.len_mm.to_bits());
        assert_eq!(gather.to_mm.to_bits(), a.len_mm.to_bits());
    }
    assert_as_new(&mut engine, "gathered");

    // Undone twice: the table without the opening, to the bit.
    engine.submit(Command::Undo {});
    engine.submit(Command::Undo {});
    let (mut after, after_geometry, after_pdf) = table(&mut engine);
    after.revision = before.revision;
    assert_eq!(after, before, "undone: the view");
    assert!(after_geometry == before_geometry, "undone: the geometry");
    assert!(after_pdf == before_pdf, "undone: the PDF");
    assert_eq!(
        engine.scene().pattern.flattens(),
        flattens,
        "nothing flattened"
    );
}

/// A side of the skirt opened on the front only: the seam with the back is gathered on the
/// front side, matched as sewn; the sides of the opening do not bend.
#[test]
fn a_seam_opened_on_one_side_is_gathered_onto_the_other() {
    let mut engine = opened(SKIRT);
    let view = engine.scene().pattern.view().clone();
    let front = view.pieces[0].id;
    let (k, side) = view.pieces[0]
        .edges
        .iter()
        .enumerate()
        .find(|(_, e)| e.kind == PatternEdgeKind::Seam)
        .map(|(k, e)| (k, e.curve))
        .expect("a side seam");
    edit(&mut engine, spread_edit(front, side, Some(1.3)), 1);
    let doc = &engine.document().edges;
    assert_eq!(
        doc.spread(EdgeKey {
            piece: view.pieces[1].id,
            curve: side
        }),
        1.0,
        "a seam is not a hem: the back is not written"
    );
    let open = all_or_nothing(&engine, side, "the side by 1.3");
    let now = engine.scene().pattern.view();
    let seam = now
        .seams
        .iter()
        .find(|s| {
            s.kind == SeamKind::Join
                && s.sides
                    .iter()
                    .any(|x| x.piece == front && x.edge as usize == k)
        })
        .expect("the side seam");
    assert_eq!(seam.diff_mm, None, "matched as sewn: {seam:?}");
    let s = seam
        .sides
        .iter()
        .position(|x| x.piece == front && x.edge as usize == k)
        .expect("the front side");
    let edge = &now.pieces[0].edges[k];
    if open {
        let gather = edge.gather.expect("the front side gathered");
        assert_eq!(gather.from_mm, edge.len_mm);
        assert!(
            (seam.sewn_mm[s] - edge.len_mm / 1.3).abs() < 1e-9,
            "{seam:?}"
        );
        assert!(
            (gather.to_mm - seam.sewn_mm[1 - s]).abs() < 1e-9,
            "{seam:?}"
        );
    } else {
        println!(
            "the side of the skirt does not open by 1.3: {:?}",
            now.pieces[0].refused
        );
        assert_eq!(edge.gather, None);
    }
    assert_as_new(&mut engine, "the side opened");
}

/// An opening a piece of the line cannot take: no piece of the line is opened, each says
/// which one refuses it, and the print stops. The hem of the bodice traced for the mirror,
/// too far: by 6 the front would reach across its fold, and the back, which could open, does
/// not. (Until M3-T30e the hem of the bodice was refused at every ratio, a dart in the way
/// of its slits: hinged at the feet of the normals of the hem they pass beside it.)
#[test]
fn an_opening_refused_on_a_piece_is_refused_on_its_line() {
    let mut engine = opened(FOLDED_BODICE);
    let view = engine.scene().pattern.view().clone();
    let hem = hem_curve(&view);
    let pieces = hem_pieces(&view, hem);
    let mut refused = None;
    for (k, ratio) in [1.3, 2.0, 4.0, 6.0].into_iter().enumerate() {
        edit(
            &mut engine,
            spread_edit(pieces[0], hem, Some(ratio)),
            10 + u32::try_from(k).unwrap(),
        );
        let open = all_or_nothing(&engine, hem, &format!("×{ratio}"));
        println!("bodice hem ×{ratio}: opened {open}");
        assert_as_new(&mut engine, &format!("×{ratio}"));
        if !open {
            refused = Some(ratio);
            break;
        }
    }
    let ratio = refused.expect("the hem of the bodice refuses some opening");
    assert!(ratio > 1.3, "the hem of the bodice opens by 1.3");
    let scene = engine.scene();
    let why = scene
        .pattern
        .not_printable(&scene.pieces, &engine.document().pieces, true);
    assert!(
        matches!(why, Some(mou_core::NotPrintable::SpreadRefused { curve, .. }) if curve == hem),
        "×{ratio}: the print stops: {why:?}"
    );
}

/// The stretches of piece `piece` along `curve` that an opening is asked of: kind, ratio.
fn stretches(view: &PatternView, piece: PieceId, curve: CurveId) -> Vec<(PatternEdgeKind, f64)> {
    along(view, piece, curve)
        .iter()
        .map(|e| (e.kind, e.spread))
        .collect()
}

/// The gestures of the seed of M4 review G1 on the skirt in one piece: a node of the hem
/// dragged up beside the side line `side`, then the side line bent through a new node.
fn bend_the_side(engine: &mut Engine, side: CurveId) {
    lines::move_node(
        engine,
        NodeId(23),
        Anchor {
            face: 21_237,
            u: 0.842_676_4,
            v: 0.157_323_61,
        },
        2,
    );
    engine.submit(Command::EndGesture {
        gesture: GestureId(2),
    });
    let bend = lines::add_node(
        engine,
        Anchor {
            face: 3113,
            u: 0.059_002_59,
            v: 0.477_447_93,
        },
    );
    engine
        .apply_line_edit(
            Edit::SetCurveNodes {
                id: side,
                nodes: vec![NodeId(3), bend, NodeId(15)],
            },
            None,
            EditLabel::BendLine,
        )
        .expect("a valid bend");
    settle(engine);
}

/// D119: the view says on which stretches an opening can be asked, so that the table offers
/// its handles only there. The skirt in one piece: its side line is the seam of the skirt
/// with itself, which never opens, so none of its stretches opens, not even the free one the
/// bend makes above the hem; the waist and the hem do.
#[test]
fn a_line_sewn_to_itself_offers_no_opening() {
    let json = garments::document_json(garments::Kind::Tube, false);
    let mut engine = opened(&json);
    let (skirt, side) = (PieceId(0), CurveId(2));
    let opens = |engine: &Engine| {
        let view = engine.scene().pattern.view();
        let piece = view
            .pieces
            .iter()
            .find(|p| p.id == skirt)
            .expect("the skirt");
        piece
            .edges
            .iter()
            .map(|e| (e.curve, e.kind, e.opens))
            .collect::<Vec<_>>()
    };
    let edges = opens(&engine);
    assert!(edges.iter().any(|&(c, _, _)| c == side), "{edges:?}");
    assert!(
        edges.iter().any(|&(_, _, o)| o),
        "waist and hem open: {edges:?}"
    );
    for (curve, kind, open) in edges {
        let expected =
            curve != side && matches!(kind, PatternEdgeKind::Free | PatternEdgeKind::Seam);
        assert_eq!(open, expected, "line {curve:?}, {kind:?}");
    }
    bend_the_side(&mut engine, side);
    let edges = opens(&engine);
    assert!(
        edges
            .iter()
            .any(|&(c, k, _)| c == side && k == PatternEdgeKind::Free),
        "the bend leaves a free stretch on the side line: {edges:?}"
    );
    for (curve, kind, open) in edges {
        if curve == side {
            assert!(!open, "the side line, {kind:?}");
        }
    }
}

/// A line that is a seam of the piece with itself for a stretch and a free edge for another
/// is opened on all of them or on none (M4 review G1, the seed of `tool_edit.rs` by hand):
/// the skirt in one piece, an opening asked of its side line, then the line bent, through a
/// new node, until it leaves the skirt above the hem. A seam of a piece with itself is never
/// opened (`mou_pattern::spread`), so the free stretch is not either: the piece says that
/// the line refuses the opening and the print stops, where the free stretch alone used to
/// open by 1.2 and nothing said so. Before the bend the line is only that seam, and says so
/// too (M5-T12). Annulla brings back the table as it was, a ratio of 1 the table without the
/// refusal.
#[test]
fn a_line_sewn_to_itself_in_part_is_opened_nowhere() {
    let json = garments::document_json(garments::Kind::Tube, false);
    let mut engine = opened(&json);
    let (skirt, side) = (PieceId(0), CurveId(2));
    let seam = (PatternEdgeKind::Seam, 1.0);
    let refusal = |engine: &Engine| {
        let scene = engine.scene();
        let blocked = scene
            .pattern
            .not_printable(&scene.pieces, &engine.document().pieces, true);
        (scene.pattern.view().pieces[0].refused, blocked)
    };

    let hinge = mou_core::SpreadProblem::SelfSeam;
    let refused = (
        Some(PatternRefusal::SpreadRefused {
            curve: side,
            piece: skirt,
            why: hinge,
        }),
        Some(mou_core::NotPrintable::SpreadRefused {
            curve: side,
            piece: skirt,
            why: hinge,
        }),
    );

    // The side line is the seam of the skirt with itself, and only that: a ratio on it opens
    // nothing, and the piece says why (M3-T23, M5-T12), the skirt as it was.
    let intact = table(&mut engine);
    edit(&mut engine, spread_edit(skirt, side, Some(1.2)), 1);
    assert_eq!(
        stretches(engine.scene().pattern.view(), skirt, side),
        [seam, seam]
    );
    assert!(!all_or_nothing(
        &engine,
        side,
        "the seam of the skirt with itself"
    ));
    assert_eq!(refusal(&engine), refused);
    assert!(
        engine.pattern_geometry() == intact.1.as_slice(),
        "the seam with itself: the skirt as it was"
    );
    assert_as_new(&mut engine, "the seam of the skirt with itself");
    let closed = table(&mut engine);

    // The gestures of the seed.
    let before = engine.history().undo_len();
    bend_the_side(&mut engine, side);

    // Seam, free stretch, seam: all closed, and the piece says why.
    let view = engine.scene().pattern.view().clone();
    assert_eq!(
        stretches(&view, skirt, side),
        [seam, (PatternEdgeKind::Free, 1.0), seam]
    );
    for e in along(&view, skirt, side) {
        assert_eq!(e.asked, Some(SpreadAsk::Ratio { ratio: 1.2 }));
        assert_eq!(e.turn_deg, 0.0);
    }
    assert!(!all_or_nothing(&engine, side, "the side line bent"));
    assert_eq!(refusal(&engine), refused);
    // The two sides of the seam are as long as each other, as before the opening.
    let sewn: Vec<f64> = along(&view, skirt, side)
        .iter()
        .filter(|e| e.kind == PatternEdgeKind::Seam)
        .map(|e| e.len_mm)
        .collect();
    assert!((sewn[0] - sewn[1]).abs() < 1.0, "{sewn:?}");
    assert_as_new(&mut engine, "the side line bent");

    // A ratio of 1 (the double tap): no refusal, the same stretches.
    edit(&mut engine, spread_edit(skirt, side, None), 3);
    assert_eq!(refusal(&engine), (None, None));
    assert_eq!(
        stretches(engine.scene().pattern.view(), skirt, side),
        [seam, (PatternEdgeKind::Free, 1.0), seam]
    );
    assert_as_new(&mut engine, "the opening closed");

    // Annulla back to the skirt before the gestures: the table it had, to the bit, and the
    // refusal of the seam with itself.
    while engine.history().undo_len() > before {
        engine.submit(Command::Undo {});
        settle(&mut engine);
    }
    assert_eq!(refusal(&engine), refused);
    let (mut view, geometry, pdf) = table(&mut engine);
    view.revision = closed.0.revision;
    assert_eq!(view, closed.0, "undone: the view");
    assert!(geometry == closed.1 && pdf == closed.2, "undone: the bytes");
}

/// The same skirt bent the same way with its hem lengthened by 350 mm (M4 review G1, what
/// was seen beside it): the hem now reaches one side of the seam of the skirt with itself
/// and not the other, so the drop prolongs that side alone. Not a refusal: it is the limit
/// (3) of M2-T23, a drop is a value of its line and a side with no hem along it is not
/// lengthened (`print_warnings.rs` has it between two pieces). What must hold is that it is
/// said: the table shows the seam off by the drop, the preview lists it among the warnings
/// with the same millimetres, and the print goes on.
#[test]
fn a_hem_that_lengthens_one_side_of_a_seam_is_said_not_refused() {
    let json = garments::document_json(garments::Kind::Tube, true);
    let drop_mm = garments::longer_hem_mm(garments::Kind::Tube);
    let mut engine = opened(&json);
    let (skirt, side) = (PieceId(0), CurveId(2));
    let join = |view: &PatternView| {
        let mut joins = view.seams.iter().filter(|s| s.kind == SeamKind::Join);
        let seam = *joins.next().expect("the seam of the skirt with itself");
        assert!(joins.next().is_none(), "one seam");
        assert!(seam.sides.iter().all(|s| s.piece == skirt));
        seam
    };
    // As drawn the hem reaches both sides: lengthened alike.
    let before = join(engine.scene().pattern.view());
    assert_eq!(before.diff_mm, None);
    assert!((before.sewn_mm[0] - before.sewn_mm[1]).abs() < 0.5);

    bend_the_side(&mut engine, side);
    engine.submit(Command::PreviewPrint {
        paper: Some(Paper::A4),
        sizes: Box::default(),
    });
    settle(&mut engine);
    let view = engine.scene().pattern.view().clone();
    assert_eq!(view.pieces[0].refused, None);
    let seam = join(&view);
    let diff_mm = seam.diff_mm.expect("the seam differs");
    assert!(
        (diff_mm.abs() - drop_mm).abs() < 1.0,
        "one side is longer by the drop: {diff_mm}"
    );
    let pages = view.pages.as_ref().expect("the preview");
    assert_eq!(pages.blocked, None);
    assert!(
        pages.warnings.iter().any(|w| matches!(
            *w,
            mou_core::PrintWarning::SeamOff { label, diff_mm: d, .. }
                if label == seam.label && d.to_bits() == diff_mm.to_bits()
        )),
        "{:?}",
        pages.warnings
    );
    let (_, _, pdf) = table(&mut engine);
    assert!(!pdf.is_empty(), "printed, with the warning");
    engine.submit(Command::PreviewPrint {
        paper: None,
        sizes: Box::default(),
    });
    assert_as_new(&mut engine, "the bent skirt with a longer hem");
}

/// The cases of N1 (M2 review 2) with an opening above the lengthened hem: a node of the
/// centre front moved under a V dart on the hem, a gore made a piece and no longer one under a
/// lengthened waist. The table is that of a new engine at every step.
#[test]
fn the_cases_of_n1_with_an_opening() {
    let mut engine = opened(V_BODICE);
    let opened_lines = open_free_lines(&mut engine, 1.2, 1);
    assert!(opened_lines > 0, "the V bodice opens some line");
    assert_as_new(&mut engine, "opened");
    let id = NodeId(40);
    let at = Anchor {
        face: 2216,
        u: 0.110_112_39,
        v: 0.127_376_36,
    };
    engine
        .apply_line_edit(
            Edit::MoveNode { id, at },
            Some(GestureId(9)),
            EditLabel::MoveNode,
        )
        .expect("a node of the document");
    engine.submit(Command::EndGesture {
        gesture: GestureId(9),
    });
    assert_as_new(&mut engine, "node 40 moved");

    let mut engine = opened(BODICE_OVER_GORES);
    let opened_lines = open_free_lines(&mut engine, 1.2, 20);
    assert!(
        opened_lines > 0,
        "the bodice over the gores opens some line"
    );
    assert_as_new(&mut engine, "the free edges of the front opened");
    let id = engine.new_piece_id().expect("ids left");
    let seed = Anchor {
        face: 21535,
        u: 0.326_929_33,
        v: 0.266_546_88,
    };
    let edit_piece = Edit::AddPiece {
        id,
        seed,
        name: Box::new("Telo centro".to_owned()),
    };
    engine
        .apply_line_edit(edit_piece, None, EditLabel::AddPiece)
        .expect("a piece");
    engine
        .apply_line_edit(
            Edit::SetPieceCopies {
                id,
                copies: Copies::MirroredPair,
            },
            None,
            EditLabel::SetCopies,
        )
        .expect("copies");
    assert_as_new(&mut engine, "the centre gore made a piece");
    engine
        .apply_line_edit(Edit::RemovePiece { id }, None, EditLabel::RemovePiece)
        .expect("a piece removed");
    assert_as_new(&mut engine, "the centre gore no longer a piece");
}

/// Openings, drops, sizes and undo mixed on the skirt (rule 1 of the plan M3): at every step
/// the table of a new engine, never more than two seam tables in an update.
#[allow(clippy::too_many_lines)]
fn openings_hems_and_sizes_mixed_are_those_of_a_new_engine_with(probe: bool) {
    mou_core::scene::body::test_util::set_probe_ease(probe);
    let mut engine = opened(SKIRT);
    let view = engine.scene().pattern.view().clone();
    let hem = hem_curve(&view);
    let front = view.pieces[0].id;
    let back = view.pieces[1].id;
    let side = view.pieces[0]
        .edges
        .iter()
        .find(|e| e.kind == PatternEdgeKind::Seam)
        .expect("a side")
        .curve;
    let waist = view.pieces[1]
        .edges
        .iter()
        .find(|e| e.kind == PatternEdgeKind::Free && !e.hem && e.centre.is_none())
        .map(|e| e.curve);
    let steps: Vec<(&str, Command)> = vec![
        (
            "hem ×1.5",
            Command::Edit {
                edit: spread_edit(front, hem, Some(1.5)),
                gesture: None,
            },
        ),
        (
            "drop 100",
            Command::Edit {
                edit: Edit::SetCurveDrop {
                    curve: hem,
                    mm: 100.0,
                },
                gesture: None,
            },
        ),
        (
            "size 38",
            Command::ApplySize {
                size: 38,
                gesture: GestureId(0),
            },
        ),
        (
            "ease 10",
            Command::Edit {
                edit: ease(10.0),
                gesture: None,
            },
        ),
        (
            "side ×1.2",
            Command::Edit {
                edit: spread_edit(front, side, Some(1.2)),
                gesture: None,
            },
        ),
        (
            "hem ×2",
            Command::Edit {
                edit: spread_edit(back, hem, Some(2.0)),
                gesture: None,
            },
        ),
        (
            "size 54",
            Command::ApplySize {
                size: 54,
                gesture: GestureId(0),
            },
        ),
        (
            "drop 0",
            Command::Edit {
                edit: Edit::SetCurveDrop {
                    curve: hem,
                    mm: 0.0,
                },
                gesture: None,
            },
        ),
        ("undo", Command::Undo {}),
        (
            "ease 4",
            Command::Edit {
                edit: ease(4.0),
                gesture: None,
            },
        ),
        (
            "waist ×1.3",
            Command::Edit {
                edit: spread_edit(back, waist.unwrap_or(side), Some(1.3)),
                gesture: None,
            },
        ),
        (
            "size 44",
            Command::ApplySize {
                size: 44,
                gesture: GestureId(0),
            },
        ),
        (
            "hem closed",
            Command::Edit {
                edit: spread_edit(front, hem, None),
                gesture: None,
            },
        ),
        ("undo", Command::Undo {}),
        ("undo", Command::Undo {}),
        ("undo", Command::Undo {}),
        ("redo", Command::Redo {}),
    ];
    for (k, (what, command)) in steps.into_iter().enumerate() {
        let gesture = GestureId(100 + u32::try_from(k).expect("few steps"));
        let command = match command {
            Command::Edit { edit, .. } => Command::Edit {
                edit,
                gesture: Some(gesture),
            },
            Command::ApplySize { size, .. } => Command::ApplySize { size, gesture },
            other => other,
        };
        engine.submit(command);
        engine.submit(Command::EndGesture { gesture });
        let most = settle_counting(&mut engine);
        assert!(most <= 2, "{what}: {most} seam tables in an update");
        assert_as_new(&mut engine, what);
    }
}

/// The waist of the straight skirt opened ×1.5 with "Arriccia" on, on both pieces (M3-T26b):
/// a free edge, so no seam says it; the PDF does, on the edge of each piece and on the cover,
/// with the lengths of the table.
#[test]
fn a_gathered_free_edge_says_how_much_to_gather_in_the_pdf() {
    let mut engine = opened(SKIRT);
    let (_, _, plain) = table(&mut engine);
    let text = |pdf: &[u8]| -> Vec<String> {
        pdf_read::read(pdf)
            .pages
            .into_iter()
            .flat_map(|p| p.texts)
            .collect()
    };
    assert!(!text(&plain).iter().any(|t| t.contains("arricciare")));
    let view = engine.scene().pattern.view().clone();
    // The waist: the free line of both pieces that is not the hem (the centres are free too,
    // each on one piece; the back has the waist in two, either side of its dart).
    let hem = hem_curve(&view);
    let free_on = |k: usize| -> Vec<CurveId> {
        view.pieces[k]
            .edges
            .iter()
            .filter(|e| e.kind == PatternEdgeKind::Free && e.curve != hem)
            .map(|e| e.curve)
            .collect()
    };
    let waist = *free_on(0)
        .iter()
        .find(|c| free_on(1).contains(c))
        .expect("the waist");
    let pieces: Vec<PieceId> = view.pieces.iter().map(|p| p.id).collect();
    // Not a hem: the opening is set piece by piece.
    for (k, &piece) in pieces.iter().enumerate() {
        edit(
            &mut engine,
            spread_edit(piece, waist, Some(1.5)),
            10 + u32::try_from(k).unwrap(),
        );
    }
    let (_, _, opened_only) = table(&mut engine);
    // Opened, "Arriccia" off: a flare, nothing to gather.
    assert!(!text(&opened_only).iter().any(|t| t.contains("arricciare")));
    for (k, &piece) in pieces.iter().enumerate() {
        let edge = EdgeKey {
            piece,
            curve: waist,
        };
        edit(
            &mut engine,
            Edit::SetEdgeGathered { edge, on: true },
            2 + u32::try_from(k).unwrap(),
        );
    }
    let (view, _, pdf) = table(&mut engine);
    assert!(!pdf.is_empty(), "printable");
    let words = text(&pdf);
    let mm = |v: f64| format!("{v:.1}").replace('.', ",");
    let names = ["Davanti", "Dietro"];
    for (shown, name) in view.pieces.iter().zip(names) {
        let mut on = 0;
        for e in shown.edges.iter().filter(|e| e.curve == waist) {
            let g = e.gather.expect("gathered");
            assert!((g.from_mm / g.to_mm - 1.5).abs() < 0.01, "{g:?}");
            let says = format!("arricciare da {} a {} mm", mm(g.from_mm), mm(g.to_mm));
            assert!(words.contains(&says), "{name}, edge: {says} in {words:?}");
            let cover = format!("{name}: bordo libero ondulato, {says}");
            assert!(
                words.iter().any(|t| t.starts_with(&cover)),
                "{name}, cover: {cover} in {words:?}"
            );
            on += 1;
        }
        assert!(on > 0, "{name}: the waist");
    }
    assert_as_new(&mut engine, "the waist gathered");
}

/// A line or piece edit of the core in a gesture of its own, and the frames until settled;
/// the most seam tables one update made.
fn line_edit(engine: &mut Engine, edit: Edit, gesture: u32) -> u64 {
    let label = edit.label();
    engine
        .apply_line_edit(edit, Some(GestureId(gesture)), label)
        .expect("a valid edit");
    engine.submit(Command::EndGesture {
        gesture: GestureId(gesture),
    });
    settle_counting(engine)
}

fn fan_edit(curve: CurveId, deg: Option<f64>) -> Edit {
    Edit::SetHemFan { curve, deg }
}

/// The stretches of `piece` along `curve` that a line opens (free or seams).
fn along(view: &PatternView, piece: PieceId, curve: CurveId) -> Vec<&PatternEdgeView> {
    view.pieces
        .iter()
        .find(|p| p.id == piece)
        .expect("on the table")
        .edges
        .iter()
        .filter(|e| {
            e.curve == curve && matches!(e.kind, PatternEdgeKind::Free | PatternEdgeKind::Seam)
        })
        .collect()
}

/// Whether piece `piece` says the opening of `curve` is refused.
fn refused_on(view: &PatternView, piece: PieceId, curve: CurveId) -> bool {
    view.pieces.iter().any(|p| {
        p.id == piece
            && matches!(p.refused, Some(PatternRefusal::SpreadRefused { curve: c, .. }) if c == curve)
    })
}

/// The fan `deg` of the hem line `curve` on the pieces of the table with a hem along it and
/// "Arriccia" off: each asks it, and either every one is opened to it within 0.01° (or left
/// closed, already that open) or every one is drawn closed and says it is refused. `true` if
/// opened.
fn fan_all_or_nothing(engine: &Engine, curve: CurveId, deg: f64, what: &str) -> bool {
    let view = engine.scene().pattern.view();
    let edges = &engine.document().edges;
    let mut refused = Vec::new();
    for piece in hem_pieces(view, curve) {
        if edges.gathered(EdgeKey { piece, curve }) {
            continue;
        }
        let shown = along(view, piece, curve);
        let is_refused = refused_on(view, piece, curve);
        for e in &shown {
            assert_eq!(
                e.asked,
                Some(SpreadAsk::Fan { deg }),
                "{what}: {piece:?} asks"
            );
            if is_refused || e.spread == 1.0 {
                assert_eq!(
                    (e.spread, e.turn_deg),
                    (1.0, 0.0),
                    "{what}: {piece:?} {e:?}"
                );
            } else {
                assert!(
                    (e.turn_deg - deg).abs() <= 0.01,
                    "{what}: {piece:?} at {}°, ×{}",
                    e.turn_deg,
                    e.spread
                );
            }
        }
        refused.push(is_refused);
    }
    assert!(!refused.is_empty(), "{what}: no piece along the hem");
    assert!(
        refused.iter().all(|&r| r == refused[0]),
        "{what}: refused on some pieces only: {refused:?}"
    );
    !refused[0]
}

/// One step of [`fans_ratios_hems_gathers_and_sizes_mixed_are_those_of_a_new_engine`].
enum Step {
    /// What the UI sends.
    Ui(Command),
    /// An edit of the core (the fan of a hem is written by the drag on the table).
    Core(Edit),
}

/// Fans, ratios, drops, "Arriccia", sizes and undo mixed on the skirt (rule 1 of the plan M3,
/// D59): at every step the table of a new engine, never more than two seam tables in an
/// update, and on each hem one opening asked, never both.
#[allow(clippy::too_many_lines)]
fn fans_ratios_hems_gathers_and_sizes_mixed_are_those_of_a_new_engine_with(probe: bool) {
    mou_core::scene::body::test_util::set_probe_ease(probe);
    let mut engine = opened(SKIRT);
    let view = engine.scene().pattern.view().clone();
    let hem = hem_curve(&view);
    let front = view.pieces[0].id;
    let back = view.pieces[1].id;
    let side = view.pieces[0]
        .edges
        .iter()
        .find(|e| e.kind == PatternEdgeKind::Seam)
        .expect("a side")
        .curve;
    let gathered = |on| Edit::SetEdgeGathered {
        edge: EdgeKey {
            piece: front,
            curve: hem,
        },
        on,
    };
    let ui = |edit| {
        Step::Ui(Command::Edit {
            edit,
            gesture: None,
        })
    };
    let to_size = |size| {
        Step::Ui(Command::ApplySize {
            size,
            gesture: GestureId(0),
        })
    };
    let steps: Vec<(&str, Step)> = vec![
        (
            "drop 100",
            ui(Edit::SetCurveDrop {
                curve: hem,
                mm: 100.0,
            }),
        ),
        ("fan 60", Step::Core(fan_edit(hem, Some(60.0)))),
        ("ease 10", ui(ease(10.0))),
        ("size 38", to_size(38)),
        ("side ×1.2", ui(spread_edit(front, side, Some(1.2)))),
        ("front gathered", ui(gathered(true))),
        // A ratio on a gathered hem: on the line, the fan stays (the back keeps it).
        ("hem ×1.5", ui(spread_edit(front, hem, Some(1.5)))),
        ("size 54", to_size(54)),
        ("fan 45", Step::Core(fan_edit(hem, Some(45.0)))),
        ("ease 20", ui(ease(20.0))),
        ("front not gathered", ui(gathered(false))),
        ("undo", Step::Ui(Command::Undo {})),
        (
            "drop 0",
            ui(Edit::SetCurveDrop {
                curve: hem,
                mm: 0.0,
            }),
        ),
        ("size 44", to_size(44)),
        ("redo", Step::Ui(Command::Redo {})),
        ("undo", Step::Ui(Command::Undo {})),
        ("fan 90", Step::Core(fan_edit(hem, Some(90.0)))),
        ("ease 0", ui(ease(0.0))),
        ("undo", Step::Ui(Command::Undo {})),
        // The double tap: the line closed, whatever opened it.
        ("hem closed", ui(spread_edit(back, hem, None))),
        ("undo", Step::Ui(Command::Undo {})),
        ("undo", Step::Ui(Command::Undo {})),
    ];
    for (k, (what, step)) in steps.into_iter().enumerate() {
        let gesture = GestureId(100 + u32::try_from(k).expect("few steps"));
        match step {
            Step::Ui(command) => {
                let command = match command {
                    Command::Edit { edit, .. } => Command::Edit {
                        edit,
                        gesture: Some(gesture),
                    },
                    Command::ApplySize { size, .. } => Command::ApplySize { size, gesture },
                    other => other,
                };
                engine.submit(command);
                engine.submit(Command::EndGesture { gesture });
                let most = settle_counting(&mut engine);
                assert!(most <= 2, "{what}: {most} seam tables in an update");
            }
            Step::Core(edit) => {
                let most = line_edit(&mut engine, edit, gesture.0);
                assert!(most <= 2, "{what}: {most} seam tables in an update");
            }
        }
        // One opening asked on each hem: the fan without "Arriccia", the ratio with it.
        let doc = &engine.document().edges;
        let view = engine.scene().pattern.view();
        for piece in [front, back] {
            let edge = EdgeKey { piece, curve: hem };
            let ratio = doc.spread(edge);
            let want = match (doc.fan(hem), doc.gathered(edge)) {
                (Some(deg), false) => Some(SpreadAsk::Fan { deg }),
                _ if ratio > 1.0 => Some(SpreadAsk::Ratio { ratio }),
                _ => None,
            };
            for e in along(view, piece, hem) {
                assert_eq!(e.asked, want, "{what}: {piece:?}");
                assert_eq!(e.gathered, doc.gathered(edge), "{what}: {piece:?}");
            }
        }
        if let Some(deg) = doc.fan(hem) {
            println!(
                "{what}: opened {}",
                fan_all_or_nothing(&engine, hem, deg, what)
            );
        }
        assert_as_new(&mut engine, what);
    }
}

/// The circle skirt of the recipe (M3-T27) opened to a fan of 90° and of 45° (D59): from size
/// 38 to 54 each piece of the line keeps the fan within 0.1°, nothing refused, its ratio
/// derived under 6 and different for each piece and size. The recipe writes the fan (D59).
#[test]
fn at_a_fixed_fan_every_piece_keeps_it_at_every_size() {
    use make_golden::{Wheel, apply_size, build_wheel, engine_at_golden_size, wheel_hem};
    for (wheel, deg) in [(Wheel::Full, 90.0), (Wheel::Half, 45.0)] {
        let mut engine = engine_at_golden_size();
        lang::italian(&mut engine);
        build_wheel(&mut engine, wheel);
        let hem = wheel_hem(&engine);
        assert_eq!(engine.document().edges.fan(hem), Some(deg));
        let mut ratios = Vec::new();
        for (k, size) in (38..=54).step_by(2).enumerate() {
            apply_size(&mut engine, size, 310 + u32::try_from(k).unwrap());
            settle(&mut engine);
            let what = format!("{deg}° at {size}");
            assert!(
                fan_all_or_nothing(&engine, hem, deg, &what),
                "{what}: refused"
            );
            let view = engine.scene().pattern.view();
            let pieces = hem_pieces(view, hem);
            assert_eq!(pieces.len(), 2, "front and back");
            for piece in pieces {
                for e in along(view, piece, hem) {
                    assert!(
                        (e.turn_deg - deg).abs() <= 0.1 && e.spread > 1.0 && e.spread <= 6.0,
                        "{what}: {piece:?} at {}°, ×{}",
                        e.turn_deg,
                        e.spread
                    );
                    ratios.push((size, piece, e.spread));
                }
            }
        }
        println!("{deg}°: {ratios:?}");
        assert_as_new(&mut engine, &format!("{deg}° at 54"));
    }
}

/// A fan and a ratio on the same hem (D59): the fan holds and the ratio is ignored, kept;
/// "Arriccia" on, the ratio holds and the fan is ignored for that piece; a fan on a line that
/// is not a hem of the piece is ignored; the double tap closes both. At every step the table
/// of a new engine.
#[test]
#[allow(clippy::float_cmp)]
fn a_fan_hides_a_ratio_of_its_hem_unless_gathered() {
    let mut engine = opened(SKIRT);
    let view = engine.scene().pattern.view().clone();
    let hem = hem_curve(&view);
    let front = view.pieces[0].id;
    let back = view.pieces[1].id;
    let side = view.pieces[0]
        .edges
        .iter()
        .find(|e| e.kind == PatternEdgeKind::Seam)
        .expect("a side")
        .curve;
    edit(&mut engine, spread_edit(front, hem, Some(1.5)), 1);
    let (plain_view, _, _) = table(&mut engine);
    line_edit(&mut engine, fan_edit(hem, Some(60.0)), 2);
    let edges = &engine.document().edges;
    for piece in [front, back] {
        assert_eq!(edges.spread(EdgeKey { piece, curve: hem }), 1.5, "kept");
    }
    assert!(fan_all_or_nothing(&engine, hem, 60.0, "fan over ×1.5"));
    let view = engine.scene().pattern.view();
    assert!(along(view, front, hem).iter().all(|e| e.spread != 1.5));
    assert_as_new(&mut engine, "fan over a ratio");

    // "Arriccia" on the front: its ratio, gathered; the back keeps the fan.
    let edge = EdgeKey {
        piece: front,
        curve: hem,
    };
    edit(&mut engine, Edit::SetEdgeGathered { edge, on: true }, 3);
    let view = engine.scene().pattern.view();
    for e in along(view, front, hem) {
        assert_eq!(e.asked, Some(SpreadAsk::Ratio { ratio: 1.5 }));
        assert_eq!(e.spread, 1.5);
        assert!(e.gathered && e.gather.is_some_and(|g| !g.ease), "{e:?}");
    }
    assert!(fan_all_or_nothing(&engine, hem, 60.0, "the back"));
    assert_as_new(&mut engine, "the front gathered");
    edit(&mut engine, Edit::SetEdgeGathered { edge, on: false }, 4);

    // A fan on the side seam, which is no hem: nothing changes.
    let (before, before_geometry, before_pdf) = table(&mut engine);
    line_edit(&mut engine, fan_edit(side, Some(90.0)), 5);
    let (mut after, after_geometry, after_pdf) = table(&mut engine);
    after.revision = before.revision;
    assert_eq!(after, before, "a fan off the hems: the view");
    assert!(after_geometry == before_geometry && after_pdf == before_pdf);

    // The double tap on the hem: fan and ratios closed, in one step.
    let steps = engine.history().undo_steps();
    edit(&mut engine, spread_edit(back, hem, None), 6);
    assert_eq!(engine.history().undo_steps(), steps + 1);
    let edges = &engine.document().edges;
    assert_eq!(edges.fan(hem), None);
    for piece in [front, back] {
        assert_eq!(edges.spread(EdgeKey { piece, curve: hem }), 1.0);
    }
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(engine.document().edges.fan(hem), Some(60.0), "undone");
    assert_as_new(&mut engine, "the double tap undone");
    // A ratio set on a hem without "Arriccia" takes the place of the fan: the table of the
    // ratio alone.
    edit(&mut engine, spread_edit(front, hem, Some(1.5)), 7);
    assert_eq!(engine.document().edges.fan(hem), None);
    let (mut now, _, _) = table(&mut engine);
    now.revision = plain_view.revision;
    assert_eq!(now, plain_view, "the ratio again");
}

/// A fan no piece of the line can take (D59): a whole turn, on the skirt and on the bodice,
/// which crosses itself. No piece is opened, each says which one refuses it and still says
/// what is asked, and the print stops. (Until M3-T30e the bodice refused a quarter too, its
/// darts in the way of the slits of its hem.)
#[test]
fn a_fan_refused_on_a_piece_is_refused_on_its_line() {
    for (json, deg) in [(SKIRT, 360.0), (BODICE, 360.0)] {
        let mut engine = opened(json);
        let view = engine.scene().pattern.view().clone();
        let hem = hem_curve(&view);
        line_edit(&mut engine, fan_edit(hem, Some(deg)), 1);
        let what = format!("{deg}°");
        assert!(
            !fan_all_or_nothing(&engine, hem, deg, &what),
            "{what}: opened"
        );
        let scene = engine.scene();
        let why = scene
            .pattern
            .not_printable(&scene.pieces, &engine.document().pieces, true);
        assert!(
            matches!(why, Some(mou_core::NotPrintable::SpreadRefused { curve, .. }) if curve == hem),
            "{what}: the print stops: {why:?}"
        );
        assert_as_new(&mut engine, &what);
    }
}

/// The cases of N1 with a fan on the hems above the openings by a ratio: the table of a new
/// engine at every step.
#[test]
fn the_cases_of_n1_with_a_fan() {
    let fan_hems = |engine: &mut Engine, deg: f64, gesture: u32| {
        let view = engine.scene().pattern.view().clone();
        let mut hems: Vec<CurveId> = view
            .pieces
            .iter()
            .flat_map(|p| p.edges.iter().filter(|e| e.hem).map(|e| e.curve))
            .collect();
        hems.sort_unstable();
        hems.dedup();
        assert!(!hems.is_empty(), "a hem");
        for (k, curve) in hems.into_iter().enumerate() {
            line_edit(
                engine,
                fan_edit(curve, Some(deg)),
                gesture + u32::try_from(k).unwrap(),
            );
        }
    };
    let mut engine = opened(V_BODICE);
    open_free_lines(&mut engine, 1.2, 1);
    fan_hems(&mut engine, 40.0, 30);
    assert_as_new(&mut engine, "opened, fans on the hems");
    let at = Anchor {
        face: 2216,
        u: 0.110_112_39,
        v: 0.127_376_36,
    };
    engine
        .apply_line_edit(
            Edit::MoveNode { id: NodeId(40), at },
            Some(GestureId(9)),
            EditLabel::MoveNode,
        )
        .expect("a node of the document");
    engine.submit(Command::EndGesture {
        gesture: GestureId(9),
    });
    assert_as_new(&mut engine, "node 40 moved under a fan");

    let mut engine = opened(BODICE_OVER_GORES);
    open_free_lines(&mut engine, 1.2, 20);
    fan_hems(&mut engine, 40.0, 40);
    assert_as_new(&mut engine, "the bodice over the gores, fans on the hems");
    let id = engine.new_piece_id().expect("ids left");
    let seed = Anchor {
        face: 21535,
        u: 0.326_929_33,
        v: 0.266_546_88,
    };
    let edit_piece = Edit::AddPiece {
        id,
        seed,
        name: Box::new("Telo centro".to_owned()),
    };
    engine
        .apply_line_edit(edit_piece, None, EditLabel::AddPiece)
        .expect("a piece");
    assert_as_new(&mut engine, "the centre gore made a piece under a fan");
    engine
        .apply_line_edit(Edit::RemovePiece { id }, None, EditLabel::RemovePiece)
        .expect("a piece removed");
    assert_as_new(&mut engine, "the centre gore no longer a piece under a fan");
}

/// The ratio a piece derives for a fan is kept with its key (D59): an opening of another
/// line on the front derives the fan of the front again, not that of the back, whose ratio
/// and bytes stay; a margin derives nothing. The table is that of a new engine.
#[test]
fn a_piece_whose_key_stays_keeps_the_ratio_of_its_fan() {
    let mut engine = opened(SKIRT);
    let view = engine.scene().pattern.view().clone();
    let hem = hem_curve(&view);
    let front = view.pieces[0].id;
    let back = view.pieces[1].id;
    let side = view.pieces[0]
        .edges
        .iter()
        .find(|e| e.kind == PatternEdgeKind::Seam)
        .expect("a side")
        .curve;
    line_edit(&mut engine, fan_edit(hem, Some(60.0)), 1);
    let derived = |engine: &Engine| {
        let p = &engine.scene().pattern;
        (p.fans_derived(front), p.fans_derived(back))
    };
    let (f, b) = derived(&engine);
    assert!(f > 0 && b > 0, "both derived: {f}, {b}");
    let back_bytes = engine
        .scene()
        .pattern
        .opened(back)
        .expect("the back")
        .points
        .clone();
    edit(&mut engine, spread_edit(front, side, Some(1.2)), 2);
    let (f2, b2) = derived(&engine);
    assert!(f2 > f, "the front derived again");
    assert_eq!(b2, b, "the back kept its ratio");
    let now = &engine
        .scene()
        .pattern
        .opened(back)
        .expect("the back")
        .points;
    assert!(*now == back_bytes, "the back as it was");
    edit(
        &mut engine,
        Edit::SetEdgeAllowance {
            edge: EdgeKey {
                piece: back,
                curve: side,
            },
            mm: Some(14.0),
        },
        3,
    );
    assert_eq!(derived(&engine), (f2, b2), "a margin derives nothing");
    assert_as_new(&mut engine, "cached");
}

/// The turn of the garment along the hem `curve` (D59-bis) on every hem stretch of the table,
/// checked to be the same on all of them, with "Arriccia" off.
fn wheel_of(view: &PatternView, curve: CurveId) -> f64 {
    let mut wheels = view
        .pieces
        .iter()
        .flat_map(|p| p.edges.iter())
        .filter(|e| e.hem && e.curve == curve && !e.gathered)
        .map(|e| e.wheel_deg);
    let first = wheels.next().expect("a hem");
    assert!(wheels.all(|w| w == first), "one turn for the line");
    first
}

/// The garment counted, not the piece (D59-bis): the skirt traced for the mirror, its front on
/// the fold and its back sewn at the centre (four half pieces of fabric), at a fan of 90° is a
/// whole circle, at 45° half a circle; each piece says its own fan. Stretches that are not hems
/// say 0, a refused fan 0, and a piece with "Arriccia" on is not counted.
#[test]
#[allow(clippy::float_cmp)]
fn the_wheel_is_counted_on_the_garment() {
    let mut engine = opened(FOLDED_SKIRT);
    let view = engine.scene().pattern.view().clone();
    let hem = hem_curve(&view);
    for (deg, wheel) in [(90.0, 360.0), (45.0, 180.0)] {
        line_edit(&mut engine, fan_edit(hem, Some(deg)), 2);
        assert!(fan_all_or_nothing(&engine, hem, deg, &format!("{deg}°")));
        let view = engine.scene().pattern.view();
        let found = wheel_of(view, hem);
        println!("the folded skirt at {deg}°: the garment turns by {found}°");
        assert!(
            (found - wheel).abs() <= 4.0 * 0.01,
            "{deg}°: {found}° for {wheel}°"
        );
        for e in view.pieces.iter().flat_map(|p| &p.edges).filter(|e| !e.hem) {
            assert_eq!(e.wheel_deg, 0.0, "not a hem: {e:?}");
        }
        assert_as_new(&mut engine, &format!("{deg}°"));
    }
    // "Arriccia" on the front: the back alone is counted, the front says 0.
    let view = engine.scene().pattern.view().clone();
    let front = view
        .pieces
        .iter()
        .find(|p| p.edges.iter().any(|e| e.kind == PatternEdgeKind::Fold))
        .expect("the front on the fold")
        .id;
    let edge = EdgeKey {
        piece: front,
        curve: hem,
    };
    edit(&mut engine, Edit::SetEdgeGathered { edge, on: true }, 3);
    let view = engine.scene().pattern.view();
    assert!((wheel_of(view, hem) - 90.0).abs() <= 0.02, "the back alone");
    assert!(along(view, front, hem).iter().all(|e| e.wheel_deg == 0.0));
    assert_as_new(&mut engine, "the front gathered");
    edit(&mut engine, Edit::SetEdgeGathered { edge, on: false }, 4);
    // Refused: nothing turns.
    line_edit(&mut engine, fan_edit(hem, Some(360.0)), 5);
    if !fan_all_or_nothing(&engine, hem, 360.0, "360°") {
        assert_eq!(wheel_of(engine.scene().pattern.view(), hem), 0.0);
    }
    // Closed: 0.
    line_edit(&mut engine, fan_edit(hem, None), 6);
    assert_eq!(wheel_of(engine.scene().pattern.view(), hem), 0.0);
}

/// A whole piece without the mirror, cut once (the skirt in one piece of the tests): the
/// garment turns by the fan of its one piece.
#[test]
fn a_whole_piece_turns_the_garment_by_its_fan() {
    let mut engine = opened(&garments::document_json(garments::Kind::Tube, false));
    let view = engine.scene().pattern.view().clone();
    assert_eq!(view.pieces.len(), 1, "one piece");
    assert_eq!(view.pieces[0].copies, Copies::One);
    let hem = hem_curve(&view);
    line_edit(&mut engine, fan_edit(hem, Some(90.0)), 1);
    let opened_ = fan_all_or_nothing(&engine, hem, 90.0, "the tube at 90°");
    let view = engine.scene().pattern.view();
    let e = along(view, view.pieces[0].id, hem)[0];
    println!(
        "the tube at 90°: opened {opened_}, fan {}°, garment {}°",
        e.turn_deg, e.wheel_deg
    );
    assert!(opened_, "the tube opens to 90°");
    assert_eq!(e.wheel_deg.to_bits(), e.turn_deg.to_bits(), "{e:?}");
    assert_as_new(&mut engine, "the tube");
}

/// The turn of the garment along `curve` summed truly from the table (M3 review C, M2): every
/// piece with a hem along it and "Arriccia" off, its fan (`turnDeg`, a piece left closed with
/// the fan it has) times its pieces of fabric.
fn true_wheel(view: &PatternView, curve: CurveId) -> f64 {
    view.pieces
        .iter()
        .filter_map(|p| {
            let e = p
                .edges
                .iter()
                .find(|e| e.hem && e.curve == curve && !e.gathered)?;
            let fold = p.edges.iter().any(|e| e.kind == PatternEdgeKind::Fold);
            let two = fold || p.copies == Copies::MirroredPair;
            Some(if two { 2.0 } else { 1.0 } * e.turn_deg)
        })
        .sum()
}

/// What the table says of a fan below the fan a piece has closed (M3 review C, M2): that piece
/// stays closed and says its own fan; the garment counts it. The numbers of the review, the
/// circle skirt of `tests/golden/` at 54 with 20° on the line: the front closed at some 25.8°, the back at 20°, the garment at
/// 2 × 25.8 + 2 × 20 = 91.6° (the table said 40°).
#[test]
#[allow(clippy::float_cmp)]
fn a_piece_with_more_fan_than_its_line_shows_it_and_is_counted() {
    use make_golden::{apply_size, wheel_hem};
    let mut engine = opened(include_str!(
        "../../../tests/golden/gonna-ruota/project.json"
    ));
    let hem = wheel_hem(&engine);
    apply_size(&mut engine, 54, 900);
    settle(&mut engine);
    line_edit(&mut engine, fan_edit(hem, Some(20.0)), 901);
    let view = engine.scene().pattern.view().clone();
    let mut fans = Vec::new();
    for p in &view.pieces {
        let e = along(&view, p.id, hem)[0];
        println!(
            "{:?} at 54 with 20°: ×{}, {}°, garment {}°",
            p.id, e.spread, e.turn_deg, e.wheel_deg
        );
        assert!(p.refused.is_none(), "{:?}", p.refused);
        assert_eq!(e.asked, Some(SpreadAsk::Fan { deg: 20.0 }));
        if e.spread > 1.0 {
            assert!((e.turn_deg - 20.0).abs() <= 0.1, "{e:?}");
        } else {
            assert!(e.turn_deg > 20.0, "closed with the fan it has: {e:?}");
        }
        fans.push((e.spread, e.turn_deg));
    }
    assert!(
        fans.iter().any(|f| f.0 == 1.0) && fans.iter().any(|f| f.0 > 1.0),
        "one closed, one open: {fans:?}"
    );
    // The review read 25.8° for the front; `base_fan` says 24.97° (from the centre to the
    // side, D59; 24.78° before the fuller flanks of D208), so the garment is
    // 2 × 24.97 + 2 × 20 = 89.94°, not 91.6°: the sum is the point, and the table said 40°.
    let closed = fans.iter().find(|f| f.0 == 1.0).expect("closed").1;
    assert!(
        (closed - 24.97).abs() <= 0.05,
        "the front closed at {closed}°"
    );
    let wheel = wheel_of(&view, hem);
    assert!((wheel - true_wheel(&view, hem)).abs() <= 1e-9, "{wheel}");
    assert!(
        (wheel - (2.0 * closed + 2.0 * 20.0)).abs() <= 2.0 * 0.1,
        "the garment at {wheel}°"
    );
    assert_as_new(&mut engine, "20° at 54");
    // Below both: both closed with their fans, still counted.
    line_edit(&mut engine, fan_edit(hem, Some(5.0)), 902);
    let view = engine.scene().pattern.view().clone();
    let wheel = wheel_of(&view, hem);
    println!("5° at 54: the garment at {wheel}°");
    assert!(
        view.pieces
            .iter()
            .all(|p| along(&view, p.id, hem)[0].spread == 1.0)
    );
    assert!(
        (wheel - true_wheel(&view, hem)).abs() <= 1e-9 && wheel > 20.0,
        "{wheel}"
    );
    assert_as_new(&mut engine, "5° at 54");
}

/// One random step of [`any_steps_on_the_wheel_are_those_of_a_new_engine`].
#[derive(Clone, Debug)]
enum WheelStep {
    Fan(Option<f64>),
    Gathered(usize, bool),
    Copies(usize, bool),
    RemovePiece(usize),
    Size(u32),
    /// The ease of the garment, mm (M3-T31a).
    Ease(f32),
    Undo,
}

fn wheel_step() -> impl proptest::strategy::Strategy<Value = WheelStep> {
    use proptest::prelude::*;
    prop_oneof![
        3 => prop_oneof![
            Just(None),
            (10.0..120.0_f64).prop_map(|d| Some((d * 10.0).round() / 10.0)),
            // Below the fan some pieces have closed (M3 review C, M2).
            (0.5..15.0_f64).prop_map(|d| Some((d * 10.0).round() / 10.0)),
        ]
        .prop_map(WheelStep::Fan),
        1 => (0..2_usize, any::<bool>()).prop_map(|(k, on)| WheelStep::Gathered(k, on)),
        2 => (0..2_usize, any::<bool>()).prop_map(|(k, on)| WheelStep::Copies(k, on)),
        1 => (0..2_usize).prop_map(WheelStep::RemovePiece),
        1 => prop_oneof![Just(38_u32), Just(44), Just(54)].prop_map(WheelStep::Size),
        1 => prop_oneof![Just(0.0_f32), Just(5.0), Just(12.5), Just(20.0)].prop_map(WheelStep::Ease),
        1 => Just(WheelStep::Undo),
    ]
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig {
        cases: 12,
        ..proptest::prelude::ProptestConfig::default()
    })]

    /// The turn of the garment of each piece reads the other pieces of its line (D59-bis):
    /// fans, "Arriccia", copies, pieces removed (and given back by Annulla), sizes and eases
    /// in any order give, at every step, the table of a new engine, its `wheelDeg` among the
    /// rest.
    #[test]
    fn any_steps_on_the_wheel_are_those_of_a_new_engine(
        steps in proptest::collection::vec(wheel_step(), 1..6),
        probe in proptest::bool::ANY,
    ) {
        // The probe of `test-util`, or the true ease (M3-T31).
        mou_core::scene::body::test_util::set_probe_ease(probe);
        let mut engine = opened(SKIRT);
        // The loading of the skirt is a step of the history too: Annulla stops above it, or
        // the steps after it would find no skirt.
        let loaded = engine.history().undo_len();
        let view = engine.scene().pattern.view().clone();
        let hem = hem_curve(&view);
        let pieces: Vec<PieceId> = view.pieces.iter().map(|p| p.id).collect();
        line_edit(&mut engine, fan_edit(hem, Some(45.0)), 1);
        for (k, step) in steps.iter().enumerate() {
            let gesture = 10 + u32::try_from(k).unwrap();
            match *step {
                WheelStep::Fan(deg) => {
                    line_edit(&mut engine, fan_edit(hem, deg), gesture);
                }
                WheelStep::Gathered(i, on) => {
                    let edge = EdgeKey { piece: pieces[i], curve: hem };
                    edit(&mut engine, Edit::SetEdgeGathered { edge, on }, gesture);
                }
                WheelStep::Copies(i, pair) => {
                    let copies = if pair { Copies::MirroredPair } else { Copies::One };
                    edit(&mut engine, Edit::SetPieceCopies { id: pieces[i], copies }, gesture);
                }
                WheelStep::RemovePiece(i) => {
                    if engine.document().pieces.get(pieces[i]).is_some() {
                        line_edit(&mut engine, Edit::RemovePiece { id: pieces[i] }, gesture);
                    }
                }
                WheelStep::Size(size) => {
                    engine.submit(Command::ApplySize { size, gesture: GestureId(gesture) });
                    engine.submit(Command::EndGesture { gesture: GestureId(gesture) });
                    settle(&mut engine);
                }
                WheelStep::Ease(mm) => {
                    edit(&mut engine, ease(mm), gesture);
                }
                WheelStep::Undo => {
                    if engine.history().undo_len() > loaded {
                        engine.submit(Command::Undo {});
                        settle(&mut engine);
                    }
                }
            }
            assert_as_new(&mut engine, &format!("{steps:?}, step {k}"));
            // The garment is the true sum of what its pieces show (M3 review C, M2).
            let view = engine.scene().pattern.view();
            if view.pieces.iter().any(|p| p.edges.iter().any(|e| e.hem && e.curve == hem && !e.gathered)) {
                let wheel = wheel_of(view, hem);
                let refused = view.pieces.iter().any(|p| p.refused.is_some());
                if !refused {
                    let truly = true_wheel(view, hem);
                    proptest::prop_assert!(
                        (wheel - truly).abs() <= 1e-9,
                        "{steps:?}, step {k}: {wheel}° for {truly}°"
                    );
                }
            }
        }
    }
}

/// The probe of the ease moves the pattern (M3-T31a): what the sequences above compare is not
/// the same at every ease, so they would see an ease that does not reach the table. An ease
/// dragged in one gesture, frame by frame, then let go, is the table of a new engine; its
/// undo gives back the table without, bit for bit.
fn an_ease_moves_the_table_and_is_that_of_a_new_engine_with(probe: bool) {
    mou_core::scene::body::test_util::set_probe_ease(probe);
    let mut engine = opened(SKIRT);
    let (view, geometry, pdf) = table(&mut engine);
    let gesture = GestureId(7);
    for mm in [2.0, 6.5, 10.0] {
        engine.submit(Command::Edit {
            edit: ease(mm),
            gesture: Some(gesture),
        });
        engine.process();
    }
    engine.submit(Command::EndGesture { gesture });
    let (eased_view, eased_geometry, eased_pdf) = table(&mut engine);
    assert!(engine.scene().body.on_ease());
    assert_ne!(eased_geometry, geometry, "the probe moves the pieces");
    assert_ne!(eased_pdf, pdf);
    let lengths = |view: &PatternView| -> Vec<f64> {
        view.pieces
            .iter()
            .flat_map(|p| p.edges.iter().map(|e| e.len_mm))
            .collect()
    };
    assert_ne!(lengths(&eased_view), lengths(&view), "the edges are longer");
    assert_as_new(&mut engine, "ease 10");
    engine.submit(Command::Undo {});
    let (mut back, back_geometry, back_pdf) = table(&mut engine);
    back.revision = view.revision;
    assert_eq!(back, view, "undo: the view");
    assert!(back_geometry == geometry, "undo: the geometry");
    assert!(back_pdf == pdf, "undo: the bytes of the PDF");
}

// ---------------------------------------------------------------------------------------------
// The sequences of the ease twice (M3-T31): with the probe of `test-util`, a function of
// another shape that would show a mistake in the keys of the ease, and with the true ease of
// `mou_mesh::body::ease`, whose field waits for the end of a gesture (M3-d R2).

#[test]
fn openings_hems_and_sizes_mixed_are_those_of_a_new_engine() {
    openings_hems_and_sizes_mixed_are_those_of_a_new_engine_with(true);
}

#[test]
fn openings_hems_and_sizes_mixed_are_those_of_a_new_engine_with_the_true_ease() {
    openings_hems_and_sizes_mixed_are_those_of_a_new_engine_with(false);
}

#[test]
fn fans_ratios_hems_gathers_and_sizes_mixed_are_those_of_a_new_engine() {
    fans_ratios_hems_gathers_and_sizes_mixed_are_those_of_a_new_engine_with(true);
}

#[test]
fn fans_ratios_hems_gathers_and_sizes_mixed_are_those_of_a_new_engine_with_the_true_ease() {
    fans_ratios_hems_gathers_and_sizes_mixed_are_those_of_a_new_engine_with(false);
}

#[test]
fn an_ease_moves_the_table_and_is_that_of_a_new_engine() {
    an_ease_moves_the_table_and_is_that_of_a_new_engine_with(true);
}

#[test]
fn an_ease_moves_the_table_and_is_that_of_a_new_engine_with_the_true_ease() {
    an_ease_moves_the_table_and_is_that_of_a_new_engine_with(false);
}

// ---------------------------------------------------------------------------------------------
// Two openings on one piece (M3-T35): the sleeve of `tests/golden/corpetto-manica`, its crown
// gathered into the armhole and its hem gathered, with sizes and eases.

/// The bodice with the sleeve as traced, ease 10 mm (`tracciata.json`, beside the golden).
const SLEEVE: &str = include_str!("../../../tests/golden/corpetto-manica/tracciata.json");

/// One random step of [`two_openings_on_one_piece_are_those_of_a_new_engine`].
#[derive(Clone, Debug)]
enum SleeveStep {
    /// The ratio of the crown, `None` closed.
    Crown(Option<f64>),
    /// The ratio of the hem, `None` closed.
    Hem(Option<f64>),
    /// "Arriccia" on the hem.
    Gathered(bool),
    Size(u32),
    /// The ease of the garment, mm.
    Ease(f32),
    Undo,
}

fn sleeve_step() -> impl proptest::strategy::Strategy<Value = SleeveStep> {
    use proptest::prelude::*;
    let ratio = |most: f64| {
        prop_oneof![
            1 => Just(None),
            3 => (1.05..most).prop_map(|r: f64| Some((r * 20.0).round() / 20.0)),
        ]
    };
    prop_oneof![
        2 => ratio(1.6).prop_map(SleeveStep::Crown),
        2 => ratio(2.0).prop_map(SleeveStep::Hem),
        1 => any::<bool>().prop_map(SleeveStep::Gathered),
        2 => prop_oneof![Just(38_u32), Just(44), Just(54)].prop_map(SleeveStep::Size),
        2 => prop_oneof![Just(0.0_f32), Just(5.0), Just(10.0), Just(20.0)].prop_map(SleeveStep::Ease),
        1 => Just(SleeveStep::Undo),
    ]
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig {
        cases: 8,
        ..proptest::prelude::ProptestConfig::default()
    })]

    /// The puffed sleeve made as the golden makes it (crown ×1.4, hem gathered ×1.6), then
    /// the two openings of the same piece, "Arriccia", sizes, eases and Annulla in any order:
    /// at every step the table, the geometry and the PDF of a new engine with the document.
    #[test]
    fn two_openings_on_one_piece_are_those_of_a_new_engine(
        steps in proptest::collection::vec(sleeve_step(), 1..6),
    ) {
        mou_core::scene::body::test_util::set_probe_ease(false);
        let mut engine = opened(SLEEVE);
        let loaded = engine.history().undo_len();
        let sleeve = engine
            .document()
            .pieces
            .iter()
            .find(|p| p.name == "Manica")
            .expect("the sleeve")
            .id;
        let (crown, ring) = (CurveId(2), CurveId(11));
        let hem = EdgeKey { piece: sleeve, curve: ring };
        edit(&mut engine, spread_edit(sleeve, crown, Some(1.4)), 1);
        edit(&mut engine, Edit::SetEdgeGathered { edge: hem, on: true }, 2);
        edit(&mut engine, spread_edit(sleeve, ring, Some(1.6)), 3);
        {
            let view = engine.scene().pattern.view();
            let ratio = |curve| along(view, sleeve, curve).iter().map(|e| e.spread).fold(0.0, f64::max);
            proptest::prop_assert_eq!(ratio(crown), 1.4, "the crown is opened");
            proptest::prop_assert_eq!(ratio(ring), 1.6, "the hem is opened");
        }
        assert_as_new(&mut engine, "the puffed sleeve");
        for (k, step) in steps.iter().enumerate() {
            let gesture = 10 + u32::try_from(k).unwrap();
            match *step {
                SleeveStep::Crown(ratio) => {
                    edit(&mut engine, spread_edit(sleeve, crown, ratio), gesture);
                }
                SleeveStep::Hem(ratio) => {
                    edit(&mut engine, spread_edit(sleeve, ring, ratio), gesture);
                }
                SleeveStep::Gathered(on) => {
                    edit(&mut engine, Edit::SetEdgeGathered { edge: hem, on }, gesture);
                }
                SleeveStep::Size(size) => {
                    engine.submit(Command::ApplySize { size, gesture: GestureId(gesture) });
                    engine.submit(Command::EndGesture { gesture: GestureId(gesture) });
                    settle(&mut engine);
                }
                SleeveStep::Ease(mm) => {
                    edit(&mut engine, ease(mm), gesture);
                }
                SleeveStep::Undo => {
                    if engine.history().undo_len() > loaded {
                        engine.submit(Command::Undo {});
                        settle(&mut engine);
                    }
                }
            }
            assert_as_new(&mut engine, &format!("{steps:?}, step {k}"));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The dress (M3-T41): the half circle below a bodice whose darts divide the waist the two
// share, with fans, hems, sizes and eases.

/// The dress of `tests/golden/abito/`.
const DRESS: &str = include_str!("../../../tests/golden/abito/project.json");

/// One random step of [`any_steps_on_the_dress_are_those_of_a_new_engine`].
#[derive(Clone, Debug)]
enum DressStep {
    /// The fan of the hem of the skirt, `None` closed.
    Fan(Option<f64>),
    /// The drop of the hem, mm.
    Drop(f64),
    Size(u32),
    /// The ease of the garment, mm.
    Ease(f32),
    Undo,
}

fn dress_step() -> impl proptest::strategy::Strategy<Value = DressStep> {
    use proptest::prelude::*;
    prop_oneof![
        3 => prop_oneof![
            1 => Just(None),
            4 => (10.0..90.0_f64).prop_map(|d| Some((d * 10.0).round() / 10.0)),
        ]
        .prop_map(DressStep::Fan),
        1 => prop_oneof![Just(300.0_f64), Just(500.0), Just(700.0)].prop_map(DressStep::Drop),
        2 => prop_oneof![Just(38_u32), Just(44), Just(54)].prop_map(DressStep::Size),
        1 => prop_oneof![Just(0.0_f32), Just(5.0), Just(12.5)].prop_map(DressStep::Ease),
        1 => Just(DressStep::Undo),
    ]
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig {
        cases: 6,
        ..proptest::prelude::ProptestConfig::default()
    })]

    /// The dress as the golden has it, then fans, hems, sizes, eases and Annulla in any
    /// order: at every step the table, the geometry and the PDF of a new engine with the
    /// document.
    #[test]
    fn any_steps_on_the_dress_are_those_of_a_new_engine(
        steps in proptest::collection::vec(dress_step(), 1..5),
    ) {
        mou_core::scene::body::test_util::set_probe_ease(false);
        let mut engine = opened(DRESS);
        let loaded = engine.history().undo_len();
        let hem = make_golden::wheel_hem(&engine);
        assert_as_new(&mut engine, "the dress");
        for (k, step) in steps.iter().enumerate() {
            let gesture = 10 + u32::try_from(k).unwrap();
            match *step {
                DressStep::Fan(deg) => {
                    line_edit(&mut engine, fan_edit(hem, deg), gesture);
                }
                DressStep::Drop(mm) => {
                    line_edit(&mut engine, Edit::SetCurveDrop { curve: hem, mm }, gesture);
                }
                DressStep::Size(size) => {
                    engine.submit(Command::ApplySize { size, gesture: GestureId(gesture) });
                    engine.submit(Command::EndGesture { gesture: GestureId(gesture) });
                    settle(&mut engine);
                }
                DressStep::Ease(mm) => {
                    edit(&mut engine, ease(mm), gesture);
                }
                DressStep::Undo => {
                    if engine.history().undo_len() > loaded {
                        engine.submit(Command::Undo {});
                        settle(&mut engine);
                    }
                }
            }
            assert_as_new(&mut engine, &format!("{steps:?}, step {k}"));
        }
    }
}
