//! The centre of the garment on the table (M3-T16, D48–D50): the pieces along the centres
//! of the body with the mirror on, from the engine.
//!
//! - **The reference halves.** The bodice and the skirt of `tests/golden/` are half garments
//!   whose centres are drawn along the centre lines of the body: with the mirror on, at 38,
//!   44 and 54, every piece is `ok`, its centre is on the fold (the default of a piece that
//!   touches one centre), dead straight and upright, its other half is on the table, it is
//!   cut once on the fold, the seams between the pieces match within 0.1 mm, the cutting line
//!   is there and lies on the fold, and the PDF says "Tagliare 1 sulla piega"; the table and
//!   the PDF are those of a new engine with the same document, also when the export starts
//!   with work pending.
//! - **A half front traced with the mirror**, closed by the middle line alone: the same, and
//!   a tap on its centre on the table selects that edge.
//! - **What a change of kind redoes.** Fold → seam flattens that piece again (its centre is
//!   no longer kept straight) and makes its cut line again; seam → open flattens nothing and
//!   makes no cut line, only the seams; back to the fold flattens it again. Every step is
//!   the table of a new engine.
//! - **Two folds** on one piece are refused, with the reason, and stop the print.
//! - **The grain of a centre sewn** follows the chord of the centre (D50).

#[path = "common/lang.rs"]
mod lang;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

#[path = "common/mirrored.rs"]
mod mirrored;

// Also a module of `make_golden`, which keeps it private.
#[allow(clippy::duplicate_mod)]
#[path = "common/lines.rs"]
mod lines;

use glam::DVec2;
use make_golden::{CHECK_SIZES, GOLDEN_SIZE, Garment, apply_size};
use mou_core::{
    Anchor, CentreKind, Command, CurveId, CurveKind, EdgeKey, Edit, EditLabel, Engine, Event,
    FlattenIssueKind, FoldProblem, GestureId, LandmarkKey, Mode, NotPrintable, Paper,
    PatternEdgeKind, PatternPieceView, PatternRefusal, PatternTarget, PatternView, PieceCut,
    PieceId, PointerPhase, SelectionView, Span, UiUpdate,
};

/// How far the two sides of a seam between two pieces may differ, mm (the brief of the task).
const SIDES_MM: f64 = 0.1;

fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
}

fn events(engine: &mut Engine) -> Vec<Event> {
    engine
        .write_update_json()
        .map(|json| serde_json::from_str::<UiUpdate>(json).expect("an update"))
        .map(|u| u.events)
        .unwrap_or_default()
}

/// One edit in a gesture of its own, applied; no refusal.
fn edit(engine: &mut Engine, edit: Edit, gesture: u32) {
    let gesture = GestureId(gesture);
    engine.submit(Command::Edit {
        edit,
        gesture: Some(gesture),
    });
    engine.submit(Command::EndGesture { gesture });
    engine.process();
    let refused: Vec<_> = events(engine)
        .into_iter()
        .filter(|e| matches!(e, Event::CommandRejected { .. }))
        .collect();
    assert!(refused.is_empty(), "{refused:?}");
}

/// The golden half `garment` traced for the mirror (`common/mirrored.rs`), at `size`, on the
/// table, settled.
fn golden_half(garment: Garment, size: u32) -> Engine {
    let json = mirrored::document_json(garment);
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.process();
    if size != GOLDEN_SIZE {
        apply_size(&mut engine, size, 50);
    }
    assert!(engine.mirror_on());
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

/// A half bodice front traced with the mirror on at `size` (as in `scene_pieces.rs`): one
/// line of taut stretches from the pit of the throat round the neck, the shoulder, the armhole,
/// the side and the waist to the centre front, closed by the middle line; a piece at the bust
/// point. On the table, settled.
fn half_front(size: u32) -> (Engine, PieceId) {
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    assert!(
        engine.document().symmetry,
        "a new project has the mirror on"
    );
    if size != GOLDEN_SIZE {
        apply_size(&mut engine, size, 50);
    }
    let anchors = [
        LandmarkKey::NeckFront,
        LandmarkKey::NeckSideL,
        LandmarkKey::ShoulderL,
        LandmarkKey::UnderarmL,
        LandmarkKey::WaistSideL,
        LandmarkKey::WaistFront,
    ]
    .map(|key| lines::landmark(&engine, key));
    lines::add_curve(&mut engine, CurveKind::Geodesic, &anchors, false);
    let seed = lines::landmark(&engine, LandmarkKey::BustApexL);
    let id = engine.new_piece_id().expect("ids left");
    let edit = Edit::AddPiece {
        id,
        seed,
        name: Box::new("Davanti".to_owned()),
    };
    engine
        .apply_line_edit(edit, None, EditLabel::AddPiece)
        .expect("a valid piece");
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    (engine, id)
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
    (
        update.pattern.expect("the pattern section"),
        engine.pattern_geometry().to_vec(),
    )
}

fn points(geometry: &[f32], span: Span) -> Vec<[f32; 2]> {
    (span.offset..span.offset + span.count)
        .map(|i| [geometry[2 * i as usize], geometry[2 * i as usize + 1]])
        .collect()
}

fn piece(view: &PatternView, id: PieceId) -> &PatternPieceView {
    view.pieces
        .iter()
        .find(|p| p.id == id)
        .expect("on the table")
}

/// The PDF in A4 and its text (the content streams are not compressed).
fn export(engine: &mut Engine, what: &str) -> (Vec<u8>, String) {
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let said = events(engine);
    assert!(
        said.iter().any(|e| matches!(e, Event::ExportReady { .. })),
        "{what}: {said:?}"
    );
    let pdf = engine.take_export();
    assert!(pdf.starts_with(b"%PDF-"), "{what}: a PDF");
    let text = pdf.iter().map(|&b| char::from(b)).collect();
    (pdf, text)
}

/// A new engine with the document and the body of `engine`, on the table, settled.
fn fresh_like(engine: &Engine) -> Engine {
    let mut fresh = Engine::new();
    lang::italian(&mut fresh);
    let json = serde_json::to_string(engine.document()).expect("a document");
    fresh.submit(Command::LoadDocument { json });
    fresh.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut fresh);
    fresh
}

/// The table of `engine` is that of a new engine with its document, bit for bit.
fn same_as_new(engine: &mut Engine, what: &str) {
    let mut fresh = fresh_like(engine);
    let (mut a, ga) = table(engine);
    let (b, gb) = table(&mut fresh);
    a.revision = b.revision;
    assert_eq!(a, b, "{what}: the view");
    assert!(ga == gb, "{what}: the geometry");
}

/// What every piece on the fold shows: the fold upright and dead straight, the grain along
/// it, the other half on the table, no margin, cut once on the fold; and the cutting line on
/// the fold. Returns the edges on the fold.
fn check_fold(
    engine: &Engine,
    view: &PatternView,
    geometry: &[f32],
    id: PieceId,
    what: &str,
) -> Vec<usize> {
    let p = piece(view, id);
    let folds: Vec<usize> = (0..p.edges.len())
        .filter(|&k| p.edges[k].kind == PatternEdgeKind::Fold)
        .collect();
    assert!(!folds.is_empty(), "{what}: an edge on the fold");
    let x = points(geometry, p.edges[folds[0]].span)[0][0];
    for &k in &folds {
        let e = &p.edges[k];
        assert!(
            matches!(e.centre, Some(c) if c.is_centre()),
            "{what}: the centre of the fold"
        );
        assert_eq!(e.allowance_mm, 0.0, "{what}: no margin on the fold");
        for q in points(geometry, e.span) {
            assert_eq!(
                q[0].to_bits(),
                x.to_bits(),
                "{what}: the fold is upright to the bit"
            );
        }
    }
    let grain = points(geometry, p.grain);
    assert_eq!(
        grain[0][0].to_bits(),
        grain[1][0].to_bits(),
        "{what}: the grain"
    );
    assert!(grain[1][1] < grain[0][1], "{what}: the grain points up");
    // The other half: from one end of the fold to the other, beyond it.
    let other = points(geometry, p.unfolded);
    assert!(other.len() >= 3, "{what}: the other half");
    let ends = [other[0], other[other.len() - 1]];
    for end in ends {
        assert_eq!(
            end[0].to_bits(),
            x.to_bits(),
            "{what}: the other half starts on the fold"
        );
    }
    let outline = points(geometry, p.outline);
    // Within a micron of the fold is on it (the points are `f32` in the buffer).
    let side = |q: [f32; 2]| -> i8 {
        let d = q[0] - x;
        if d.abs() < 1e-3 {
            0
        } else if d > 0.0 {
            1
        } else {
            -1
        }
    };
    let inside = outline
        .iter()
        .map(|&q| side(q))
        .find(|&s| s != 0)
        .expect("off the fold");
    assert!(
        other.iter().all(|&q| side(q) != inside),
        "{what}: the other half is beyond the fold: x {x}, inside {inside}, {:?} / {:?}",
        &other[..other.len().min(6)],
        &outline[..outline.len().min(6)]
    );
    // Its frame holds both halves.
    assert!(
        other
            .iter()
            .chain(&outline)
            .all(|q| q[0] >= 0.0 && q[1] >= 0.0),
        "{what}: in the frame"
    );
    assert_eq!(p.refused, None, "{what}");
    assert!(p.cut_line.count > 0, "{what}: a cutting line");
    let cut = engine.scene().pattern.cut_line(id).expect("on the table");
    assert!(
        cut.fold.is_some(),
        "{what}: the cutting line runs along the fold"
    );
    let listed = engine.pieces_view().pieces.iter().find(|q| q.id == id);
    assert_eq!(listed.map(|q| q.cut), Some(PieceCut::Fold), "{what}");
    folds
}

/// The seams between two pieces match within [`SIDES_MM`], printed as on the table.
fn check_seams(engine: &Engine, what: &str) {
    let table = engine.scene().pattern.seams();
    for seam in &table.seams {
        let [a, b] = seam.len_mm;
        assert!(
            (a - b).abs() < SIDES_MM,
            "{what}: seam {} of {a} and {b} mm",
            seam.label
        );
    }
}

#[test]
fn the_golden_halves_on_the_fold_at_three_sizes() {
    for garment in Garment::ALL {
        for size in CHECK_SIZES {
            let what = format!("{garment:?} {size}");
            let mut engine = golden_half(garment, size);
            let (view, geometry) = table(&mut engine);
            assert_eq!(view.pieces.len(), 2, "{what}: front and back on the table");
            for p in &view.pieces {
                assert!(
                    matches!(
                        p.issue,
                        None | Some(
                            FlattenIssueKind::Snug
                                | FlattenIssueKind::Loose
                                | FlattenIssueKind::Tight
                        )
                    ),
                    "{what}: {:?}",
                    p.issue
                );
                assert!(!p.stale, "{what}");
                check_fold(
                    &engine,
                    &view,
                    &geometry,
                    p.id,
                    &format!("{what} {:?}", p.id),
                );
            }
            check_seams(&engine, &what);
            same_as_new(&mut engine, &what);
            let (pdf, text) = export(&mut engine, &what);
            for said in [
                "(Tagliare 1 sulla piega)",
                "(CENTRO DAVANTI \\227 sulla piega del tessuto)",
                "(CENTRO DIETRO \\227 sulla piega del tessuto)",
            ] {
                assert!(text.contains(said), "{what}: {said}");
            }
            let mut fresh = fresh_like(&engine);
            assert!(
                export(&mut fresh, &what).0 == pdf,
                "{what}: the PDF of a new engine"
            );
            // An export with every piece still to flatten finishes them first: the same bytes.
            let mut cold = Engine::new();
            lang::italian(&mut cold);
            let json = serde_json::to_string(engine.document()).expect("a document");
            cold.submit(Command::LoadDocument { json });
            cold.submit(Command::SetMode {
                mode: Mode::Pattern,
            });
            cold.set_clock(Some(slow_clock));
            cold.process();
            assert!(
                cold.curves_pending() > 0 || cold.pattern_pending() > 0,
                "{what}"
            );
            assert!(
                export(&mut cold, &what).0 == pdf,
                "{what}: exported with work pending"
            );
        }
    }
}

/// A clock that moves 5 ms at every reading: a few units of work per update.
fn slow_clock() -> f64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NOW: AtomicU64 = AtomicU64::new(0);
    #[allow(clippy::cast_precision_loss)]
    let now = NOW.fetch_add(5, Ordering::Relaxed) as f64;
    now
}

#[test]
fn a_half_front_traced_with_the_mirror_is_on_the_fold_and_its_centre_is_touched() {
    for size in CHECK_SIZES {
        let what = format!("half front {size}");
        let (mut engine, id) = half_front(size);
        let (view, geometry) = table(&mut engine);
        let folds = check_fold(&engine, &view, &geometry, id, &what);
        let p = piece(&view, id);
        let fold = &p.edges[folds[0]];
        assert_eq!(
            fold.curve,
            CurveId::CENTRE_FRONT,
            "{what}: the middle line itself"
        );
        assert_eq!(fold.centre, Some(CurveId::CENTRE_FRONT), "{what}");
        same_as_new(&mut engine, &what);
        let (_, text) = export(&mut engine, &what);
        assert!(text.contains("(Tagliare 1 sulla piega)"), "{what}");

        // A tap on the fold selects it: down and up on the edge.
        let at = points(&geometry, fold.span)[1];
        let at = [at[0] + p.at_mm[0], at[1] + p.at_mm[1]];
        let target = PatternTarget::Edge {
            piece: id,
            curve: fold.curve,
        };
        for phase in [PointerPhase::Down, PointerPhase::Up] {
            engine.submit(Command::PatternPointer {
                phase,
                gesture: GestureId(70),
                at_mm: at,
                target,
            });
        }
        engine.process();
        let said = events(&mut engine);
        assert!(
            !said
                .iter()
                .any(|e| matches!(e, Event::CommandRejected { .. })),
            "{what}: {said:?}"
        );
        assert_eq!(
            engine.interaction().selection,
            Some(SelectionView::Edge {
                piece: id,
                curve: CurveId::CENTRE_FRONT
            }),
            "{what}: the centre selected"
        );
        // A change of the pieces keeps it selected while the mirror is on.
        edit(
            &mut engine,
            Edit::SetPieceName {
                id,
                name: "Davanti a specchio".to_owned(),
            },
            71,
        );
        settle(&mut engine);
        assert!(
            matches!(
                engine.interaction().selection,
                Some(SelectionView::Edge { .. })
            ),
            "{what}"
        );
    }
}

/// The counts of what the table made: flattenings of each piece, cut lines of each piece, seam
/// tables.
fn counts(engine: &Engine, ids: &[PieceId]) -> (Vec<u64>, Vec<u64>, u64) {
    let pattern = &engine.scene().pattern;
    (
        ids.iter().map(|&id| pattern.piece_flattens(id).0).collect(),
        ids.iter().map(|&id| pattern.piece_finishes(id).1).collect(),
        pattern.seam_tables(),
    )
}

#[test]
fn the_kind_of_a_centre_redoes_only_what_it_must() {
    let mut engine = golden_half(Garment::Skirt, GOLDEN_SIZE);
    let ids: Vec<PieceId> = engine.document().pieces.ids().to_vec();
    let front = ids[0];
    let centre = EdgeKey {
        piece: front,
        curve: CurveId::CENTRE_FRONT,
    };
    let mut gesture = 80;
    let mut step = |engine: &mut Engine, kind: Option<CentreKind>| {
        let before = counts(engine, &ids);
        gesture += 1;
        edit(engine, Edit::SetEdgeCentre { edge: centre, kind }, gesture);
        settle(engine);
        let after = counts(engine, &ids);
        let delta =
            |a: &[u64], b: &[u64]| -> Vec<u64> { a.iter().zip(b).map(|(x, y)| x - y).collect() };
        (
            delta(&after.0, &before.0),
            delta(&after.1, &before.1),
            after.2 - before.2,
        )
    };
    let kind_of = |engine: &mut Engine| -> Vec<PatternEdgeKind> {
        let (view, _) = table(engine);
        piece(&view, front)
            .edges
            .iter()
            .filter(|e| e.centre == Some(CurveId::CENTRE_FRONT))
            .map(|e| e.kind)
            .collect()
    };
    let twins = |engine: &mut Engine| -> usize {
        let (view, _) = table(engine);
        view.seams
            .iter()
            .filter(|s| s.sides[0] == s.sides[1] && s.sides[0].piece == front)
            .count()
    };
    assert!(
        kind_of(&mut engine)
            .iter()
            .all(|&k| k == PatternEdgeKind::Fold)
    );

    // Fold → seam: the front is flattened again (the centre is no longer kept straight), its
    // cut line made again, the back untouched.
    let (flat, cut, tables) = step(&mut engine, Some(CentreKind::Seam));
    assert_eq!(flat, [1, 0], "fold → seam: flattened");
    assert_eq!(cut[1], 0, "fold → seam: the cut line of the back");
    assert!(cut[0] >= 1, "fold → seam: the cut line of the front");
    assert!(
        (1..=2).contains(&tables),
        "fold → seam: {tables} seam tables"
    );
    assert!(
        kind_of(&mut engine)
            .iter()
            .all(|&k| k == PatternEdgeKind::CentreSeam)
    );
    assert_eq!(twins(&mut engine), 1, "the front sewn to its copy");
    let listed = engine.pieces_view().pieces.iter().find(|p| p.id == front);
    assert_eq!(listed.map(|p| p.cut), Some(PieceCut::Pair));
    same_as_new(&mut engine, "seam");

    // Seam → open: nothing flattened, the seams found again, and the cut line of the front:
    // the margin of a seam is whole up to its ends, that of a free edge is not (D155).
    let (flat, cut, tables) = step(&mut engine, Some(CentreKind::Open));
    assert_eq!(flat, [0, 0], "seam → open: nothing flattened");
    assert_eq!(cut, [1, 0], "seam → open: the cut line of the front");
    assert!(
        (1..=2).contains(&tables),
        "seam → open: {tables} seam tables"
    );
    assert!(
        kind_of(&mut engine)
            .iter()
            .all(|&k| k == PatternEdgeKind::CentreOpen)
    );
    assert_eq!(twins(&mut engine), 0, "open: no seam with the copy");
    same_as_new(&mut engine, "open");

    // Back to the default, the fold: flattened again.
    let (flat, cut, _) = step(&mut engine, None);
    assert_eq!(flat, [1, 0], "open → fold: flattened");
    assert_eq!(cut[1], 0, "open → fold");
    assert!(
        kind_of(&mut engine)
            .iter()
            .all(|&k| k == PatternEdgeKind::Fold)
    );
    same_as_new(&mut engine, "fold again");
}

#[test]
fn two_folds_on_one_piece_are_refused_and_stop_the_print() {
    // The skirt without its side seam: one piece from the centre front round to the centre
    // back (the back is the twin of the front), its back a seam by default.
    let mut engine = golden_half(Garment::Skirt, GOLDEN_SIZE);
    let (view, _) = table(&mut engine);
    let ids: Vec<PieceId> = engine.document().pieces.ids().to_vec();
    let side = view
        .seams
        .iter()
        .find(|s| s.sides[0].piece != s.sides[1].piece)
        .map(|s| piece(&view, s.sides[0].piece).edges[s.sides[0].edge as usize].curve)
        .expect("the side seam");
    engine
        .apply_line_edit(Edit::RemoveCurve { id: side }, None, EditLabel::DeleteLine)
        .expect("the side goes");
    settle(&mut engine);
    let (view, geometry) = table(&mut engine);
    assert_eq!(view.pieces.len(), 1, "one piece round the body");
    let whole = view.pieces[0].id;
    assert_eq!(whole, ids[0]);
    let kinds: Vec<_> = view.pieces[0]
        .edges
        .iter()
        .filter_map(|e| e.centre.map(|c| (c, e.kind)))
        .collect();
    assert!(
        kinds.contains(&(CurveId::CENTRE_FRONT, PatternEdgeKind::Fold)),
        "{kinds:?}"
    );
    assert!(
        kinds.contains(&(CurveId::CENTRE_BACK, PatternEdgeKind::CentreSeam)),
        "{kinds:?}"
    );
    check_fold(&engine, &view, &geometry, whole, "the whole skirt");
    let (_, text) = export(&mut engine, "front on the fold, back sewn");
    assert!(text.contains("(Tagliare 1 sulla piega)"));

    // The back on the fold too: refused, why, and the print stops.
    let back = EdgeKey {
        piece: whole,
        curve: CurveId::CENTRE_BACK,
    };
    edit(
        &mut engine,
        Edit::SetEdgeCentre {
            edge: back,
            kind: Some(CentreKind::Fold),
        },
        90,
    );
    settle(&mut engine);
    let (view, _) = table(&mut engine);
    let p = &view.pieces[0];
    assert_eq!(
        p.refused,
        Some(PatternRefusal::NotOnFold {
            why: FoldProblem::TwoFolds
        })
    );
    assert_eq!(p.cut_line.count, 0, "no cutting line");
    assert_eq!(p.unfolded.count, 0, "no other half");
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let said = events(&mut engine);
    assert!(
        said.iter().any(|e| matches!(
            e,
            Event::CommandRejected {
                print: Some(NotPrintable::NotOnFold {
                    why: FoldProblem::TwoFolds,
                    ..
                }),
                ..
            }
        )),
        "{said:?}"
    );
    same_as_new(&mut engine, "two folds");
}

#[test]
fn the_grain_of_a_centre_sewn_follows_its_chord() {
    for size in CHECK_SIZES {
        let what = format!("half front sewn at the centre, {size}");
        let (mut engine, id) = half_front(size);
        edit(
            &mut engine,
            Edit::SetEdgeCentre {
                edge: EdgeKey {
                    piece: id,
                    curve: CurveId::CENTRE_FRONT,
                },
                kind: Some(CentreKind::Seam),
            },
            100,
        );
        settle(&mut engine);
        let (view, geometry) = table(&mut engine);
        let p = piece(&view, id);
        assert_eq!(p.refused, None, "{what}");
        assert_eq!(p.unfolded.count, 0, "{what}: no other half");
        let centre: Vec<_> = p
            .edges
            .iter()
            .filter(|e| e.kind == PatternEdgeKind::CentreSeam)
            .collect();
        assert_eq!(centre.len(), 1, "{what}");
        let line = points(&geometry, centre[0].span);
        let [a, b] =
            [line[0], line[line.len() - 1]].map(|q| DVec2::new(f64::from(q[0]), f64::from(q[1])));
        let chord = b - a;
        assert!(
            chord.x.abs() < 1e-3,
            "{what}: the chord of the centre is upright: {chord}"
        );
        let grain = points(&geometry, p.grain);
        assert_eq!(
            grain[0][0].to_bits(),
            grain[1][0].to_bits(),
            "{what}: the grain"
        );
        // The centre curves on paper as on the body: it is not kept straight.
        let bow = line
            .iter()
            .map(|q| (f64::from(q[0]) - a.x).abs())
            .fold(0.0, f64::max);
        println!(
            "{what}: chord {:.1} mm, the centre bows {bow:.2} mm off it",
            chord.length()
        );
        same_as_new(&mut engine, &what);
        let (_, text) = export(&mut engine, &what);
        assert!(text.contains("(Tagliare 2: uno in specchio)"), "{what}");
        assert!(text.contains("(CENTRO DAVANTI \\227 cucitura)"), "{what}");
    }
}

/// The garments traced for the mirror (`tests/golden/*-piega`, M3-T20) stand the right way up
/// on the table at every size, also where a centre is sewn or open (its chord is the grain,
/// and the turn that makes it upright once left the piece upside down: the hem of the back
/// of the skirt on top, the waist of the back of the bodice at the bottom).
#[test]
fn the_garments_traced_for_the_mirror_stand_the_right_way_up() {
    use make_golden::Folded;
    // The curves of the recipes, in document order: (high on the body, low on the body).
    let curves = |garment: Folded| match garment {
        Folded::Skirt => (0, 1),
        Folded::Bodice => (0, 4),
    };
    for garment in Folded::ALL {
        for size in CHECK_SIZES {
            let what = format!("{} at {size}", garment.dir());
            let path = make_golden::golden_dir()
                .join(garment.dir())
                .join("project.json");
            let json = std::fs::read_to_string(&path).expect("a golden project");
            let mut engine = Engine::new();
            lang::italian(&mut engine);
            engine.submit(Command::LoadDocument { json });
            engine.process();
            apply_size(&mut engine, size, 50);
            engine.submit(Command::SetMode {
                mode: Mode::Pattern,
            });
            settle(&mut engine);
            let (view, geometry) = table(&mut engine);
            let (high, low) = curves(garment);
            let height = |p: &PatternPieceView, curve: u32| {
                let ys: Vec<f32> = p
                    .edges
                    .iter()
                    .filter(|e| e.curve.0 == curve)
                    .flat_map(|e| points(&geometry, e.span))
                    .map(|q| q[1])
                    .collect();
                assert!(!ys.is_empty(), "{what}: no edge on the curve {curve}");
                ys.iter().sum::<f32>() / f32::from(u16::try_from(ys.len()).expect("a few points"))
            };
            for p in &view.pieces {
                assert_eq!(p.refused, None, "{what}");
                assert!(
                    height(p, high) < height(p, low),
                    "{what}: piece {} upside down (y down: the top of the garment has the smaller y)",
                    p.id.0
                );
            }
            if garment == Folded::Skirt {
                for p in &view.pieces {
                    let hem: Vec<u32> = p
                        .edges
                        .iter()
                        .filter(|e| e.hem)
                        .map(|e| e.curve.0)
                        .collect();
                    assert_eq!(hem, [1], "{what}: piece {}: the hem is the hem", p.id.0);
                }
            }
        }
    }
}

fn now_ms() -> f64 {
    static ORIGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    ORIGIN
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
        * 1000.0
}

/// The outline of piece `id` on the table (its frame moved to `at_mm`), with whether it is
/// stale.
fn shown(engine: &Engine, id: PieceId) -> (Vec<DVec2>, bool) {
    let view = engine.scene().pattern.view();
    let geometry = engine.pattern_geometry();
    let p = piece(view, id);
    let at = DVec2::new(f64::from(p.at_mm[0]), f64::from(p.at_mm[1]));
    let outline = points(geometry, p.outline)
        .into_iter()
        .map(|q| at + DVec2::new(f64::from(q[0]), f64::from(q[1])))
        .collect();
    (outline, p.stale)
}

/// How far the polyline `a` goes from the closed polyline `b`, mm: the largest distance of a
/// point of `a` from `b`.
fn away(from: &[DVec2], to: &[DVec2]) -> f64 {
    from.iter()
        .map(|&point| {
            to.windows(2)
                .map(|w| {
                    let (start, end) = (w[0], w[1]);
                    let dir = end - start;
                    let along = ((point - start).dot(dir) / dir.length_squared()).clamp(0.0, 1.0);
                    if along.is_finite() {
                        point.distance(start + along * dir)
                    } else {
                        point.distance(start)
                    }
                })
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max)
}

/// A clock that moves 4 ms at every reading: a machine some times slower than the one of the
/// numbers of M3-T13b, where every unit of work costs a reading: two or three units per frame.
fn slow_machine() -> f64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NOW: AtomicU64 = AtomicU64::new(0);
    #[allow(clippy::cast_precision_loss)]
    let now = NOW.fetch_add(4, Ordering::Relaxed) as f64;
    now
}

/// The apex of a dart of the front of the bodice on the fold dragged along its leg, one point
/// of its path per frame, with `clock`, then left until the front settles. Returns, per frame
/// of the drag, whether the table changed and whether the front was a preview; then the
/// frames until it settles, how far the settled outline is from the last preview shown in
/// the frame of the flattening (the shape: barycentre at the origin, the fold upright) and on
/// the table (the shape and where the layout puts it); 0 if it was settled already.
fn drag_a_dart(clock: fn() -> f64) -> (Vec<(bool, bool)>, u32, f64, f64) {
    let mut engine = golden_half(Garment::Bodice, GOLDEN_SIZE);
    let front = engine.document().pieces.ids()[0];
    let (view, _) = table(&mut engine);
    let dart = piece(&view, front)
        .edges
        .iter()
        .find(|e| e.kind == PatternEdgeKind::Dart)
        .map(|e| e.curve)
        .expect("a dart on the front");
    let nodes = engine
        .document()
        .lines
        .curve(dart)
        .expect("a line")
        .nodes
        .to_vec();
    let apex = nodes[nodes.len() - 1];
    let stops: Vec<Anchor> = {
        let scene = engine.scene();
        let path = &scene.curves.get(dart).expect("derived").path().path.points;
        let topo = scene.body.topology();
        // From the apex back along the leg, a point at a time.
        path.iter()
            .rev()
            .skip(1)
            .take(6)
            .filter_map(|p| mou_core::scene::path_point_anchor(topo, p))
            .collect()
    };
    assert!(stops.len() >= 4, "points along the leg");
    let shape = |engine: &Engine| -> Vec<DVec2> {
        let outline = engine.scene().pattern.outline(front).expect("on the table");
        outline.points.clone()
    };
    engine.set_clock(Some(clock));
    let gesture = GestureId(120);
    let mut frames = Vec::new();
    let mut revision = engine.scene().pattern.view().revision;
    for &at in &stops {
        engine
            .apply_line_edit(
                Edit::MoveNode { id: apex, at },
                Some(gesture),
                EditLabel::MoveNode,
            )
            .expect("the apex moves");
        engine.process();
        engine.write_update_json();
        let now = engine.scene().pattern.view().revision;
        frames.push((now != revision, shown(&engine, front).1));
        revision = now;
    }
    engine.submit(Command::EndGesture { gesture });
    let ((mut last, mut stale), mut last_shape) = (shown(&engine, front), shape(&engine));
    let mut waited = 0;
    let (mut moved, mut reshaped) = (0.0, 0.0);
    while stale {
        engine.process();
        engine.write_update_json();
        waited += 1;
        let ((outline, now_stale), now_shape) = (shown(&engine, front), shape(&engine));
        if now_stale {
            (last, last_shape) = (outline, now_shape);
        } else {
            moved = away(&outline, &last).max(away(&last, &outline));
            reshaped = away(&now_shape, &last_shape).max(away(&last_shape, &now_shape));
        }
        stale = now_stale;
        assert!(waited < 1000, "the front settles");
    }
    engine.set_clock(None);
    settle(&mut engine);
    same_as_new(&mut engine, "after the drag");
    (frames, waited, reshaped, moved)
}

/// The probe of the drag beside the table (M3-T16; the flattening in two stages of
/// M3-T13b). What the user sees: at every frame of the drag a new table, the front a faded
/// preview when the frame could not settle it; once the finger stops, a few frames until it
/// settles, and how far it then moves. On the machine of the test (real clock) and on a slow
/// one (every unit of work 4 ms): the slow one shows the preview at every frame of the drag.
/// Prints the numbers; asserts only what does not depend on the machine.
#[test]
fn a_dart_dragged_beside_the_table_shows_its_preview_and_then_settles() {
    for (name, clock) in [
        ("this machine", now_ms as fn() -> f64),
        ("a slow machine", slow_machine),
    ] {
        let (frames, waited, reshaped, moved) = drag_a_dart(clock);
        println!(
            "{name}: drag frames (new table, preview) {frames:?}; settled {waited} frames after \
             the finger stopped; the shape moved {reshaped:.2} mm, on the table {moved:.2} mm"
        );
        assert!(
            frames.iter().all(|f| f.0),
            "{name}: a new table at every frame"
        );
        if name == "a slow machine" {
            assert!(
                frames.iter().all(|f| f.1),
                "{name}: the preview at every frame"
            );
            assert!(waited > 0 && reshaped > 0.0, "{name}");
        }
    }
}

/// `tests/data/mirrored_bodice.json`, the golden bodice traced for the mirror: what the e2e of
/// the web app opens (`apps/web/e2e/fold.spec.ts`). It is the document of the recipe of
/// `common/mirrored.rs`; `MOU_WRITE_DATA=1` writes it again.
#[test]
fn the_mirrored_bodice_of_the_e2e_is_that_of_the_recipe() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/mirrored_bodice.json");
    let doc = mirrored::document(Garment::Bodice);
    if std::env::var_os("MOU_WRITE_DATA").is_some() {
        let json = serde_json::to_string_pretty(&doc).expect("a document");
        std::fs::write(&path, json + "\n").expect("written");
    }
    let text = std::fs::read_to_string(&path).expect("the data of the e2e");
    let stored: mou_core::Document = serde_json::from_str(&text).expect("a document");
    assert_eq!(stored, doc, "MOU_WRITE_DATA=1 writes it again");
    assert!(stored.symmetry);
}
