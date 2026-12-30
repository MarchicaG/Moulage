//! The hem after a gesture that changes which edges of a piece are free (M2 review 2, N1):
//! the table, its geometry and the PDF are those a new engine gives for the same document.
//!
//! Two cases of the review. A bodice whose waist dart is drawn as a V on the hem, the hem
//! lengthened by 100 mm: a node of the centre front moved a little makes the outline of the
//! front start from another edge, and the legs of the V must be read on the new outline. A
//! bodice over the lines of a skirt in gores, its waist lengthened by 40 mm: the centre gore
//! made a piece turns half of the waist of the front from a hem into a seam.

use std::sync::atomic::{AtomicU64, Ordering};

use mou_core::{
    Anchor, CentreKind, Command, Copies, CurveId, EdgeKey, Edit, EditLabel, Engine, GestureId,
    Mode, NodeId, Paper, PatternEdgeKind, PatternView, PieceId,
};
use serde::Deserialize;

const V_BODICE: &str = include_str!("data/v_bodice.json");
const BODICE_OVER_GORES: &str = include_str!("data/bodice_over_gores.json");
const DRESS: &str = include_str!("../../../tests/golden/abito/project.json");
/// The bodice of N2 (M2 review 3): a wide V at the waist, legs lines 7 and 8, its mouth as
/// long as its longer leg at size 54.
const V_WAIST_BODICE: &str = include_str!("data/v_waist_bodice.json");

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
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

/// The table, its geometry and the bytes of the A4 PDF.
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
    assert!(pdf.starts_with(b"%PDF-"), "{what}: a PDF");
    assert!(pdf == fresh_pdf, "{what}: the bytes of the PDF");
}

#[test]
fn a_node_moved_by_a_v_dart_on_a_lengthened_hem() {
    let mut engine = opened(V_BODICE);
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
}

#[test]
fn a_gore_made_a_piece_under_a_lengthened_hem() {
    let mut engine = opened(BODICE_OVER_GORES);
    assert_as_new(&mut engine, "opened");
    let id = engine.new_piece_id().expect("ids left");
    let seed = Anchor {
        face: 21535,
        u: 0.326_929_33,
        v: 0.266_546_88,
    };
    let edit = Edit::AddPiece {
        id,
        seed,
        name: Box::new("Telo centro".to_owned()),
    };
    engine
        .apply_line_edit(edit, None, EditLabel::AddPiece)
        .expect("a piece");
    let edit = Edit::SetPieceCopies {
        id,
        copies: Copies::MirroredPair,
    };
    engine
        .apply_line_edit(edit, None, EditLabel::SetCopies)
        .expect("copies");
    assert_as_new(&mut engine, "the centre gore made a piece");
    engine
        .apply_line_edit(Edit::RemovePiece { id }, None, EditLabel::RemovePiece)
        .expect("a piece removed");
    assert_as_new(&mut engine, "the centre gore no longer a piece");
}

/// The bodice of a dress has the corners of a seam along the waist while the skirt is a piece,
/// those of a hem when it is not (D154): its cutting line is made again when the seam goes and
/// when it comes back, by an edit or by undo, and is that of a new engine. The skirt of the
/// back says nothing to the front bodice.
#[test]
fn a_skirt_made_or_deleted_below_a_bodice_cuts_its_waist_again() {
    let mut engine = opened(DRESS);
    assert_as_new(&mut engine, "opened");
    let pieces: Vec<PieceId> = engine.scene().pattern.seam_pieces().collect();
    let [bodice, back, skirt, back_skirt] = pieces[..] else {
        panic!("{pieces:?}: not the four pieces of the dress");
    };
    let cut = |engine: &Engine, id| engine.scene().pattern.cut_line(id).expect("cut").clone();
    let outline = |engine: &Engine, id| engine.scene().pattern.opened(id).expect("cut").clone();
    let sewn = [bodice, back].map(|id| cut(&engine, id));
    let outlines = [bodice, back].map(|id| outline(&engine, id));
    let remove = |engine: &mut Engine, id| {
        engine
            .apply_line_edit(Edit::RemovePiece { id }, None, EditLabel::RemovePiece)
            .expect("a piece removed");
    };
    remove(&mut engine, skirt);
    assert_as_new(&mut engine, "without the front of the skirt");
    assert_ne!(cut(&engine, bodice), sewn[0], "the waist is a hem");
    assert_eq!(cut(&engine, back), sewn[1], "the back is sewn as before");
    remove(&mut engine, back_skirt);
    assert_as_new(&mut engine, "without the skirt");
    assert_ne!(cut(&engine, back), sewn[1], "the waist of the back too");
    // The stitching lines do not know.
    assert_eq!([bodice, back].map(|id| outline(&engine, id)), outlines);
    engine.submit(Command::Undo {});
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_as_new(&mut engine, "the skirt back");
    assert_eq!([bodice, back].map(|id| cut(&engine, id)), sewn);
    // Nothing cut again while nothing changes.
    let cuts = engine.scene().pattern.cut_lines();
    settle(&mut engine);
    assert_eq!(engine.scene().pattern.cut_lines(), cuts);
}

/// A centre sewn to its mirrored copy keeps its margin whole up to a neckline without one; left
/// open it is cut along the neckline (D155). The cutting line follows, and is that of a new
/// engine.
#[test]
fn a_centre_sewn_or_open_next_to_a_bound_neckline_is_cut_again() {
    let mut engine = opened(DRESS);
    let (piece, centre, necks) = {
        let view = engine.scene().pattern.view();
        let back = view
            .pieces
            .iter()
            .find(|p| {
                p.edges
                    .iter()
                    .any(|e| e.kind == PatternEdgeKind::CentreSeam)
            })
            .expect("a centre sewn");
        let of = |kind| {
            let edges = back.edges.iter().filter(move |e| e.kind == kind && !e.hem);
            edges.map(|e| e.curve).collect::<Vec<_>>()
        };
        (
            back.id,
            of(PatternEdgeKind::CentreSeam)[0],
            of(PatternEdgeKind::Free),
        )
    };
    let edit = |engine: &mut Engine, edit: Edit| {
        engine.submit(Command::Edit {
            edit,
            gesture: None,
        });
        settle(engine);
    };
    for curve in necks {
        let edge = EdgeKey { piece, curve };
        edit(
            &mut engine,
            Edit::SetEdgeAllowance {
                edge,
                mm: Some(0.0),
            },
        );
    }
    let cut = |engine: &Engine| engine.scene().pattern.cut_line(piece).expect("cut").clone();
    let sewn = cut(&engine);
    assert_as_new(&mut engine, "the neckline without a margin");
    let edge = EdgeKey {
        piece,
        curve: centre,
    };
    let kind = |engine: &mut Engine, kind| {
        edit(
            engine,
            Edit::SetEdgeCentre {
                edge,
                kind: Some(kind),
            },
        );
    };
    kind(&mut engine, CentreKind::Open);
    assert_as_new(&mut engine, "the centre open");
    assert_ne!(cut(&engine), sewn, "open, cut along the neckline");
    kind(&mut engine, CentreKind::Seam);
    assert_as_new(&mut engine, "the centre sewn again");
    assert_eq!(cut(&engine), sewn);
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

/// N2 (M2 review 3, M3-T04b): a hem on the line of a leg of a V at the limit of the rule
/// (the bodice of N2 at size 54, the V not a dart, its leg on line 8 a hem). Whatever the
/// drop, and on new outlines under it (every node of the V nudged), the legs are found
/// once, before the hems: no update makes more than two seam tables, the leg is lengthened
/// like any hem, and the table is that of a new engine. With the rule on the lengthened
/// outline, the legs change with the drop and the finish goes round again.
#[test]
fn a_hem_on_the_leg_of_a_wide_v_takes_two_seam_tables_at_most() {
    let leg = CurveId(8);
    let mut engine = opened(V_WAIST_BODICE);
    engine.submit(Command::ApplySize {
        size: 54,
        gesture: GestureId(1),
    });
    assert!(settle_counting(&mut engine) <= 2, "size 54");
    let hem = |engine: &Engine| {
        engine.scene().pattern.view().pieces[0]
            .edges
            .iter()
            .find(|e| e.curve == leg)
            .map(|e| (e.hem, e.drop_mm))
    };
    assert_eq!(
        hem(&engine),
        Some((true, 0.0)),
        "the leg on line 8 is a hem"
    );
    let nodes: Vec<(NodeId, Anchor)> = {
        let lines = &engine.document().lines;
        let ends: Vec<NodeId> = [CurveId(7), leg]
            .iter()
            .filter_map(|&id| lines.curve(id))
            .flat_map(|curve| curve.nodes.iter().copied())
            .collect();
        lines
            .node_ids()
            .iter()
            .zip(lines.node_anchors())
            .filter(|(id, _)| ends.contains(id))
            .map(|(&id, &at)| (id, at))
            .collect()
    };
    assert_eq!(nodes.len(), 3, "the nodes of the V");
    let mut gesture = 10;
    for mm in [40.0, 100.0] {
        gesture += 1;
        engine.submit(Command::Edit {
            edit: Edit::SetCurveDrop { curve: leg, mm },
            gesture: Some(GestureId(gesture)),
        });
        engine.submit(Command::EndGesture {
            gesture: GestureId(gesture),
        });
        let most = settle_counting(&mut engine);
        assert!(
            most <= 2,
            "{mm} mm on the leg: {most} seam tables in an update"
        );
        assert_eq!(
            hem(&engine),
            Some((true, mm)),
            "{mm} mm: the leg lengthened"
        );
        assert_as_new(&mut engine, &format!("{mm} mm on the leg"));
        for (k, &(id, at)) in nodes.iter().enumerate() {
            gesture += 1;
            // Towards the middle of its triangle: still inside it.
            let t = if k % 2 == 0 { 0.05 } else { 0.1 };
            let at = Anchor {
                u: at.u + (1.0 / 3.0 - at.u) * t,
                v: at.v + (1.0 / 3.0 - at.v) * t,
                ..at
            };
            engine
                .apply_line_edit(
                    Edit::MoveNode { id, at },
                    Some(GestureId(gesture)),
                    EditLabel::MoveNode,
                )
                .expect("a node of the V");
            engine.submit(Command::EndGesture {
                gesture: GestureId(gesture),
            });
            let most = settle_counting(&mut engine);
            assert!(
                most <= 2,
                "{mm} mm, node {} moved: {most} seam tables",
                id.0
            );
            assert_as_new(&mut engine, &format!("{mm} mm, node {} moved", id.0));
        }
    }
}

/// The ease of the garment (M3-T31a) mixed with the hem on the leg of the V of N2: an ease is
/// a new working surface, as a size, so the legs, the hems and the seams follow it, and at
/// every step the table is that of a new engine, never more than two seam tables in an
/// update. The ease is the probe of `test-util` (an offset along the normals) or the true one:
/// either truly moves the body.
fn an_ease_on_the_hem_of_a_wide_v_is_that_of_a_new_engine_with(probe: bool) {
    mou_core::scene::body::test_util::set_probe_ease(probe);
    let leg = CurveId(8);
    let mut engine = opened(V_WAIST_BODICE);
    let node = engine.document().lines.node_ids()[0];
    let at = engine.document().lines.node_anchors()[0];
    let mut gesture = 20;
    let mut step = |engine: &mut Engine, what: &str, edit: Edit| {
        gesture += 1;
        match edit {
            Edit::MoveNode { .. } => {
                let label = edit.label();
                engine
                    .apply_line_edit(edit, Some(GestureId(gesture)), label)
                    .expect("a node of the document");
            }
            edit => engine.submit(Command::Edit {
                edit,
                gesture: Some(GestureId(gesture)),
            }),
        }
        engine.submit(Command::EndGesture {
            gesture: GestureId(gesture),
        });
        let most = settle_counting(engine);
        assert!(most <= 2, "{what}: {most} seam tables in an update");
        assert_as_new(engine, what);
    };
    engine.submit(Command::ApplySize {
        size: 54,
        gesture: GestureId(1),
    });
    settle(&mut engine);
    step(&mut engine, "ease 10", Edit::SetEase { mm: 10.0 });
    step(
        &mut engine,
        "drop 40",
        Edit::SetCurveDrop {
            curve: leg,
            mm: 40.0,
        },
    );
    step(&mut engine, "ease 20", Edit::SetEase { mm: 20.0 });
    let moved = Anchor {
        u: at.u + (1.0 / 3.0 - at.u) * 0.05,
        v: at.v + (1.0 / 3.0 - at.v) * 0.05,
        ..at
    };
    step(
        &mut engine,
        "a node moved",
        Edit::MoveNode {
            id: node,
            at: moved,
        },
    );
    step(&mut engine, "ease 0", Edit::SetEase { mm: 0.0 });
    engine.submit(Command::Undo {});
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_as_new(&mut engine, "two undos: ease 20, the node back");
    assert_eq!(engine.document().fit.ease_mm, 20.0);
}

/// The sequences of the review of M2 (third round, N2) whose table was not that of a new
/// engine: the calls the probe `incr3` made on the engine, by its seed and sequence, from the
/// bodice of N2 opened (`incr3-15`, sequence 67, is not here: it diverged only from the
/// engine its recipe left, not from the document opened; M3-T04b in `docs/DECISIONS.md`).
const N2_SEQUENCES: &str = include_str!("data/n2_sequences.json");

/// A call of a sequence of [`N2_SEQUENCES`].
#[derive(Deserialize)]
enum Call {
    /// [`V_WAIST_BODICE`] opened.
    OpenVWaistBodice,
    Submit(Command),
    Process,
    /// Frames until no curve is stale and, in the pattern mode, no piece waits, then one more.
    Settle,
    /// Everything marked dirty, a frame, the update written.
    Full,
    /// An edit of the line or piece tools, in gesture `id`.
    LineEdit(Edit, u32),
    /// The slow clock: 3 ms a reading.
    SlowClock,
    TakeExport,
    /// The table settled in the pattern mode, its view, geometry and PDF against a new
    /// engine's.
    Compare,
}

static TICKS: AtomicU64 = AtomicU64::new(0);

#[allow(clippy::cast_precision_loss)]
fn slow_clock() -> f64 {
    TICKS.fetch_add(1, Ordering::Relaxed) as f64 * 3.0
}

/// The settle of the probe: the pattern counts only in the pattern mode.
fn settle_probe(engine: &mut Engine) {
    engine.process();
    let mut frames = 0;
    while engine.curves_pending() > 0
        || (engine.pattern_pending() > 0 && engine.interaction().mode == Mode::Pattern)
    {
        engine.process();
        frames += 1;
        assert!(frames < 100_000, "the engine never settles");
    }
    engine.process();
}

/// The view, geometry and A4 PDF of the table, as the probe read them.
fn probe_table(engine: &mut Engine) -> (PatternView, Vec<f32>, Vec<u8>) {
    let geometry = engine.pattern_geometry().to_vec();
    engine.mark_all_dirty();
    engine.process();
    let _ = engine.write_update_json();
    let view = engine.scene().pattern.view().clone();
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let pdf = engine.take_export();
    let _ = engine.write_update_json();
    (view, geometry, pdf)
}

/// N2 (M2 review 3): the sequences that left a V dart with a hem on its leg, or a table that
/// differed from a new engine's, give at every check the table of a new engine: view,
/// geometry and the bytes of the PDF.
#[test]
fn the_sequences_of_n2_are_those_of_a_new_engine() {
    let sequences: Vec<(String, Vec<Call>)> =
        serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(N2_SEQUENCES)
            .expect("the sequences")
            .into_iter()
            .map(|(name, calls)| (name, serde_json::from_value(calls).expect("the calls")))
            .collect();
    assert_eq!(sequences.len(), 5);
    for (name, calls) in &sequences {
        let mut engine = Engine::new();
        let mut checks = 0;
        for call in calls {
            match call {
                Call::OpenVWaistBodice => engine.submit(Command::LoadDocument {
                    json: V_WAIST_BODICE.to_owned(),
                }),
                Call::Submit(command) => engine.submit(command.clone()),
                Call::Process => {
                    engine.process();
                }
                Call::Settle => settle_probe(&mut engine),
                Call::Full => {
                    engine.mark_all_dirty();
                    engine.process();
                    let _ = engine.write_update_json();
                }
                Call::LineEdit(edit, id) => {
                    let label = edit.label();
                    // A node the body refuses changes nothing, as in the probe.
                    let _ = engine.apply_line_edit(edit.clone(), Some(GestureId(*id)), label);
                }
                Call::SlowClock => engine.set_clock(Some(slow_clock)),
                Call::TakeExport => {
                    let _ = engine.take_export();
                }
                Call::Compare => {
                    checks += 1;
                    settle_probe(&mut engine);
                    if engine.interaction().mode != Mode::Pattern {
                        engine.submit(Command::SetMode {
                            mode: Mode::Pattern,
                        });
                        settle_probe(&mut engine);
                    }
                    settle_probe(&mut engine);
                    let json = serde_json::to_string(engine.document()).expect("a document");
                    let (view, geometry, pdf) = probe_table(&mut engine);
                    let mut fresh = Engine::new();
                    fresh.submit(Command::LoadDocument { json });
                    fresh.process();
                    fresh.submit(Command::SetMode {
                        mode: Mode::Pattern,
                    });
                    settle_probe(&mut fresh);
                    let (mut fresh_view, fresh_geometry, fresh_pdf) = probe_table(&mut fresh);
                    fresh_view.revision = view.revision;
                    assert_eq!(view, fresh_view, "{name}, check {checks}: the view");
                    assert!(
                        geometry == fresh_geometry,
                        "{name}, check {checks}: the geometry"
                    );
                    assert!(
                        pdf == fresh_pdf,
                        "{name}, check {checks}: the bytes of the PDF"
                    );
                }
            }
        }
        println!("{name}: {} calls, {checks} checks", calls.len());
    }
}

// ---------------------------------------------------------------------------------------------
// The sequences of the ease twice (M3-T31): with the probe of `test-util`, a function of
// another shape that would show a mistake in the keys of the ease, and with the true ease of
// `mou_mesh::body::ease`, whose field waits for the end of a gesture (M3-d R2).

#[test]
fn an_ease_on_the_hem_of_a_wide_v_is_that_of_a_new_engine() {
    an_ease_on_the_hem_of_a_wide_v_is_that_of_a_new_engine_with(true);
}

#[test]
fn an_ease_on_the_hem_of_a_wide_v_is_that_of_a_new_engine_with_the_true_ease() {
    an_ease_on_the_hem_of_a_wide_v_is_that_of_a_new_engine_with(false);
}
