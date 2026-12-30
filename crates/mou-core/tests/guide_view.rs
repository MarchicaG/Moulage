//! The facts of the guide (M5-T01, D105): `GuideView` is derived like every view, the same
//! for a new engine on the same document in the same mode, whatever came before; "traced" is
//! what "Ricalca" refuses as `overlapsLine`; `highlightReference` is view state only.

#[path = "common/lines.rs"]
mod lines;

#[allow(dead_code, clippy::duplicate_mod)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

#[allow(dead_code)]
#[path = "common/garments.rs"]
mod garments;

use mou_core::{
    Anchor, CentreKind, Command, CurveId, EdgeKey, Edit, Engine, Event, GestureId, GuideView, Mode,
    NotPrintable, Paper, PieceId, PrintMissing, PrintMissingWhy, RefLineKey, RejectReason,
    SpreadProblem, UiUpdate,
};
use proptest::prelude::*;

/// The documents of two reference garments, as the UI sends them.
const GOLDEN: [&str; 2] = [
    include_str!("../../../tests/golden/gonna/project.json"),
    include_str!("../../../tests/golden/corpetto/project.json"),
];

const MODES: [Mode; 4] = [Mode::Body, Mode::Lines, Mode::Pieces, Mode::Pattern];

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

/// The update of the next frame, parsed.
fn update(engine: &mut Engine) -> Option<UiUpdate> {
    engine
        .write_update_json()
        .map(|json| serde_json::from_str(json).expect("a valid update"))
}

fn engine_with(json: &str, symmetry: Option<bool>) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    if let Some(on) = symmetry {
        engine.submit(Command::Edit {
            edit: Edit::SetSymmetry { on },
            gesture: None,
        });
    }
    settle(&mut engine);
    engine
}

/// A new engine on the document of `old`, through its file, in the mode of `old` with its
/// print preview, settled.
fn fresh_like(old: &mut Engine, preview: Option<Paper>) -> Engine {
    old.submit(Command::SaveDocument {});
    old.process();
    let json = old.take_document();
    let mut fresh = Engine::new();
    fresh.submit(Command::LoadDocument { json });
    fresh.submit(Command::SetMode {
        mode: old.interaction().mode,
    });
    fresh.submit(Command::PreviewPrint {
        paper: preview,
        sizes: Box::default(),
    });
    settle(&mut fresh);
    fresh
}

fn rejected_as(events: &[Event], reason: RejectReason) -> bool {
    events
        .iter()
        .any(|e| matches!(e, Event::CommandRejected { reason: r, .. } if *r == reason))
}

/// For every reference, `traced` names it exactly when "Ricalca" refuses it as
/// `overlapsLine`; a reference traced is undone again.
fn check_against_ricalca(engine: &mut Engine) {
    settle(engine);
    let traced = engine.guide_view().traced.clone();
    for key in RefLineKey::ALL {
        let undo = engine.history().undo_len();
        engine.submit(Command::TraceReference { line: key });
        engine.process();
        let events = update(engine).map(|u| u.events).unwrap_or_default();
        assert_eq!(
            rejected_as(&events, RejectReason::OverlapsLine),
            traced.contains(&key),
            "{key:?}, traced {traced:?}, mirror {}",
            engine.document().symmetry
        );
        if engine.history().undo_len() > undo {
            engine.submit(Command::Undo {});
            settle(engine);
            assert_eq!(engine.guide_view().traced, traced, "{key:?} undone");
        }
    }
}

#[test]
fn a_new_project_has_only_the_middle_line() {
    let mut engine = Engine::new();
    settle(&mut engine);
    let first = update(&mut engine).expect("the first update");
    assert_eq!(
        first.guide,
        Some(GuideView {
            traced: vec![RefLineKey::CenterFront, RefLineKey::CenterBack],
            closed_zones: 0,
            pieces: 0,
            printable: false,
            missing: Some(PrintMissing {
                why: PrintMissingWhy::NotShown {},
                piece: None,
                curve: None,
            }),
            hem_dropped: false,
            centre_seams: 0,
            snug: None,
        }),
        "the mirror is on in a new project"
    );
    // Nothing changes: the section is not sent again and nothing is tested again.
    let tests = engine.scene().guide.tests();
    engine.process();
    assert_eq!(update(&mut engine).and_then(|u| u.guide), None);
    assert_eq!(engine.scene().guide.tests(), tests);
}

/// Frames at rest do no work for the guide, in every mode, with pieces on the table or not.
#[test]
fn frames_at_rest_count_nothing() {
    for (json, mode) in [
        (None, Mode::Lines),
        (Some(GOLDEN[0]), Mode::Pattern),
        (Some(GOLDEN[1]), Mode::Pieces),
        (Some(GOLDEN[1]), Mode::Body),
    ] {
        let mut engine = Engine::new();
        if let Some(json) = json {
            engine.submit(Command::LoadDocument {
                json: json.to_owned(),
            });
        }
        engine.submit(Command::SetMode { mode });
        settle(&mut engine);
        update(&mut engine);
        let guide = &engine.scene().guide;
        let (counts, tests) = (guide.counts(), guide.tests());
        for _ in 0..50 {
            engine.process();
            assert_eq!(update(&mut engine).and_then(|u| u.guide), None);
        }
        let guide = &engine.scene().guide;
        assert_eq!(guide.counts(), counts, "{mode:?}");
        assert_eq!(guide.tests(), tests, "{mode:?}");
    }
}

/// A slider held: the references are not tested during the gesture, once at its end.
#[test]
fn a_gesture_tests_once_at_its_end() {
    let mut engine = engine_with(GOLDEN[0], None);
    let traced = engine.guide_view().traced.clone();
    let tests = engine.scene().guide.tests();
    let gesture = GestureId(7);
    for k in 1..=10 {
        engine.submit(Command::Edit {
            edit: Edit::SetMeasurement {
                key: mou_core::Measurement::Hips,
                value_mm: 980.0 + f64::from(k),
            },
            gesture: Some(gesture),
        });
        engine.process();
    }
    assert_eq!(
        engine.scene().guide.tests(),
        tests,
        "nothing during the gesture"
    );
    engine.submit(Command::EndGesture { gesture });
    settle(&mut engine);
    assert_eq!(engine.scene().guide.tests(), tests + 1, "once at its end");
    assert_eq!(engine.guide_view().traced, traced);
}

#[test]
fn a_traced_reference_is_traced_until_undone() {
    let mut engine = Engine::new();
    engine.submit(Command::Edit {
        edit: Edit::SetSymmetry { on: false },
        gesture: None,
    });
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    update(&mut engine);
    assert_eq!(engine.guide_view().traced, []);
    engine.submit(Command::TraceReference {
        line: RefLineKey::Waist,
    });
    settle(&mut engine);
    let sent = update(&mut engine).and_then(|u| u.guide).expect("sent");
    assert_eq!(sent.traced, [RefLineKey::Waist]);
    engine.submit(Command::TraceReference {
        line: RefLineKey::SideL,
    });
    settle(&mut engine);
    assert_eq!(
        engine.guide_view().traced,
        [RefLineKey::Waist, RefLineKey::SideL]
    );
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(engine.guide_view().traced, [RefLineKey::Waist]);
    // In the lines mode without pieces there is no cut: no zone is counted.
    assert_eq!(engine.guide_view().closed_zones, 0);
}

#[test]
fn traced_is_what_ricalca_refuses() {
    for json in GOLDEN {
        for symmetry in [false, true] {
            let mut engine = engine_with(json, Some(symmetry));
            engine.submit(Command::SetMode { mode: Mode::Lines });
            check_against_ricalca(&mut engine);
        }
    }
    let mut engine = Engine::new();
    engine.submit(Command::SetMode { mode: Mode::Lines });
    for line in [RefLineKey::Waist, RefLineKey::Hips, RefLineKey::SideR] {
        engine.submit(Command::TraceReference { line });
    }
    check_against_ricalca(&mut engine);
    assert_eq!(
        engine.guide_view().traced,
        [
            RefLineKey::CenterFront,
            RefLineKey::CenterBack,
            RefLineKey::Waist,
            RefLineKey::Hips,
            RefLineKey::SideL,
            RefLineKey::SideR,
        ],
        "with the mirror on the right side is its twin on the left"
    );
}

/// The skirt of reference on the table: its pieces, zones that are pieces, and "printable"
/// as the print bar says it from the preview.
#[test]
fn the_skirt_on_the_table() {
    let mut engine = engine_with(GOLDEN[0], None);
    let guide = engine.guide_view().clone();
    let ok = engine
        .pieces_view()
        .pieces
        .iter()
        .filter(|p| p.status == mou_core::PieceStatus::Ok)
        .count();
    assert!(ok > 0);
    assert_eq!(guide.pieces as usize, ok);
    assert!(guide.closed_zones >= guide.pieces, "{guide:?}");
    assert!(!guide.printable, "the table is not looked at");
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.submit(Command::PreviewPrint {
        paper: Some(Paper::A4),
        sizes: Box::default(),
    });
    settle(&mut engine);
    let pages = engine
        .scene()
        .pattern
        .view()
        .pages
        .clone()
        .expect("the preview");
    let bar_ready = pages.blocked.is_none() && pages.warnings.iter().all(|w| w.is_note());
    assert_eq!(engine.guide_view().printable, bar_ready, "{pages:?}");
    assert!(bar_ready, "the reference skirt prints: {pages:?}");
    assert_eq!(engine.guide_view().missing, None);
    // Back to the lines: the table is not looked at any more.
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    assert!(!engine.guide_view().printable);
    assert_eq!(
        engine.guide_view().missing.map(|m| m.why),
        Some(PrintMissingWhy::NotShown {})
    );
}

/// Why the pattern does not print is a fact of the core, with the piece and the edge to select
/// (M5-T10): a document with no piece says so; the skirt in one piece with an opening on its
/// side line, which is its seam with itself, names that line and the skirt (M5-T12); as a new
/// engine; a ratio of 1 makes it ready again.
#[test]
fn the_guide_says_what_keeps_the_print() {
    let mut engine = Engine::new();
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    assert_eq!(
        engine.guide_view().missing,
        Some(PrintMissing {
            why: PrintMissingWhy::Blocked {
                why: NotPrintable::NoPieces {},
            },
            piece: None,
            curve: None,
        })
    );

    let json = garments::document_json(garments::Kind::Tube, false);
    let mut engine = engine_with(&json, None);
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    assert_eq!(engine.guide_view().missing, None);
    let (skirt, side) = (PieceId(0), CurveId(2));
    let edge = EdgeKey {
        piece: skirt,
        curve: side,
    };
    engine.submit(Command::Edit {
        edit: Edit::SetEdgeSpread {
            edge,
            ratio: Some(1.2),
        },
        gesture: None,
    });
    settle(&mut engine);
    let guide = engine.guide_view().clone();
    assert!(!guide.printable);
    assert_eq!(
        guide.missing,
        Some(PrintMissing {
            why: PrintMissingWhy::Blocked {
                why: NotPrintable::SpreadRefused {
                    curve: side,
                    piece: skirt,
                    why: SpreadProblem::SelfSeam,
                },
            },
            piece: Some(skirt),
            curve: Some(side),
        })
    );
    let fresh = fresh_like(&mut engine, None);
    assert_eq!(&guide, fresh.guide_view());
    engine.submit(Command::Edit {
        edit: Edit::SetEdgeSpread { edge, ratio: None },
        gesture: None,
    });
    settle(&mut engine);
    assert_eq!(engine.guide_view().missing, None);
    assert!(engine.guide_view().printable);
}

/// The recipe of the guided skirt (M5-T03), step by step: each step is seen by a fact.
#[test]
fn the_guided_skirt_step_by_step() {
    use make_golden::{GUIDED_STEPS, GuidedStep};
    let mut seen = Vec::new();
    for n in 1..=GUIDED_STEPS.len() {
        let mut engine = Engine::new();
        make_golden::apply_size(&mut engine, make_golden::GOLDEN_SIZE, 1);
        make_golden::build_guided_steps(&mut engine, &GUIDED_STEPS[..n]);
        engine.submit(Command::PreviewPrint {
            paper: Some(Paper::A4),
            sizes: Box::default(),
        });
        settle(&mut engine);
        let guide = engine.guide_view().clone();
        match GUIDED_STEPS[n - 1] {
            GuidedStep::Trace(key) => assert!(guide.traced.contains(&key), "{guide:?}"),
            GuidedStep::Piece { .. } => {
                assert_eq!(guide.pieces as usize, seen.len() - 2, "{guide:?}");
            }
            GuidedStep::Hem { .. } => assert!(guide.hem_dropped, "{guide:?}"),
            GuidedStep::CentreBackSeam => assert_eq!(guide.centre_seams, 1, "{guide:?}"),
            // The ease of the garment: no fact of its own.
            GuidedStep::Ease { .. } => {}
        }
        let preview = engine_preview(&engine);
        let fresh = fresh_like(&mut engine, preview);
        assert_eq!(&guide, fresh.guide_view(), "step {n}");
        seen.push(guide);
    }
    // Before the hem and the centre back neither fact is on; the whole skirt prints.
    let pieces_done = &seen[4];
    assert_eq!(pieces_done.pieces, 2);
    assert!(pieces_done.closed_zones >= 2);
    assert!(!pieces_done.hem_dropped);
    assert_eq!(pieces_done.centre_seams, 0, "front and back on the fold");
    let last = seen.last().expect("steps");
    assert!(last.hem_dropped && last.printable, "{last:?}");
}

/// The paper of the preview of `engine` in the pattern mode.
fn engine_preview(engine: &Engine) -> Option<Paper> {
    engine
        .scene()
        .pattern
        .view()
        .pages
        .as_ref()
        .map(|p| p.paper)
}

#[test]
fn highlight_reference_is_view_state() {
    let mut engine = engine_with(GOLDEN[0], None);
    update(&mut engine);
    let (doc, undo) = (engine.document().clone(), engine.history().undo_len());
    let segs = engine.scene().draw.segs.len();
    let waist = engine.scene().body.ref_line(RefLineKey::Waist).points.len();
    engine.submit(Command::HighlightReference {
        line: Some(RefLineKey::Waist),
    });
    engine.process();
    assert_eq!(engine.highlighted_reference(), Some(RefLineKey::Waist));
    // A closed ring: one segment per point, twice (halo and line), drawn in the body mode too.
    assert_eq!(engine.scene().draw.segs.len(), segs + 2 * waist);
    assert_eq!(engine.document(), &doc);
    assert_eq!(engine.history().undo_len(), undo);
    let sent = update(&mut engine);
    assert!(sent.is_none_or(|u| u.history.is_none() && u.guide.is_none()));
    engine.submit(Command::SaveDocument {});
    engine.process();
    assert!(!engine.take_document().contains("highlight"));
    engine.submit(Command::HighlightReference { line: None });
    engine.process();
    assert_eq!(engine.highlighted_reference(), None);
    assert_eq!(engine.scene().draw.segs.len(), segs);
}

#[derive(Clone, Debug)]
enum Step {
    Trace(usize),
    Undo,
    Redo,
    Mode(usize),
    Size(u32),
    Symmetry(bool),
    /// A piece on one of the seeds.
    Piece(usize),
    Highlight(Option<usize>),
    Preview(bool),
    Load(usize),
    /// A hem drop on the `k`-th line, mm.
    Drop(usize, u8),
    /// The kind of a centre edge of the `k`-th piece: back or front, fold, seam, open or none.
    Centre(usize, bool, usize),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        5 => (0..RefLineKey::COUNT).prop_map(Step::Trace),
        2 => Just(Step::Undo),
        1 => Just(Step::Redo),
        3 => (0..MODES.len()).prop_map(Step::Mode),
        1 => prop::sample::select(vec![38_u32, 44, 54]).prop_map(Step::Size),
        1 => any::<bool>().prop_map(Step::Symmetry),
        3 => (0..SEEDS).prop_map(Step::Piece),
        1 => prop::option::of(0..RefLineKey::COUNT).prop_map(Step::Highlight),
        1 => any::<bool>().prop_map(Step::Preview),
        1 => (0..GOLDEN.len()).prop_map(Step::Load),
        2 => (0..8_usize, 0..3_u8).prop_map(|(k, mm)| Step::Drop(k, mm)),
        2 => (0..4_usize, any::<bool>(), 0..4_usize).prop_map(|(k, back, kind)| Step::Centre(k, back, kind)),
    ]
}

const SEEDS: usize = 6;

/// Seeds on the torso, between the bust and the hips, front, sides and back.
fn seeds(engine: &Engine) -> Vec<Anchor> {
    let waist = lines::line_height(engine, RefLineKey::Waist);
    let hips = lines::line_height(engine, RefLineKey::Hips);
    let mid = f32::midpoint(waist, hips);
    [0.0, 60.0, 180.0]
        .into_iter()
        .flat_map(|a| {
            [
                lines::torso_point(engine, mid, a),
                lines::torso_point(engine, waist + 80.0, a),
            ]
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: std::env::var("PROPTEST_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(12),
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// After any sequence of commands, the facts are those of a new engine on the same
    /// document, in the same mode, with the same preview; `highlightReference` never touches
    /// the document nor the history.
    #[test]
    fn the_guide_is_that_of_a_new_engine(
        start in 0..=GOLDEN.len(),
        steps in proptest::collection::vec(step(), 1..10),
    ) {
        let mut engine = match start.checked_sub(1) {
            Some(k) => engine_with(GOLDEN[k], None),
            None => Engine::new(),
        };
        let seeds = seeds(&engine);
        let mut preview = None;
        let mut next_piece = 100;
        for (k, s) in steps.iter().enumerate() {
            let gesture = GestureId(10 + u32::try_from(k).expect("few steps"));
            match *s {
                Step::Trace(i) => engine.submit(Command::TraceReference { line: RefLineKey::ALL[i] }),
                Step::Undo => engine.submit(Command::Undo {}),
                Step::Redo => engine.submit(Command::Redo {}),
                Step::Mode(i) => {
                    engine.submit(Command::SetMode { mode: MODES[i] });
                    preview = None;
                }
                Step::Size(size) => engine.submit(Command::ApplySize { size, gesture }),
                Step::Symmetry(on) => engine.submit(Command::Edit {
                    edit: Edit::SetSymmetry { on },
                    gesture: None,
                }),
                Step::Piece(i) => {
                    next_piece += 1;
                    engine.submit(Command::Edit {
                        edit: Edit::AddPiece {
                            id: PieceId(next_piece),
                            seed: seeds[i],
                            name: Box::default(),
                        },
                        gesture: Some(gesture),
                    });
                    engine.submit(Command::EndGesture { gesture });
                }
                Step::Highlight(line) => {
                    engine.process();
                    let (doc, undo) = (engine.document().clone(), engine.history().undo_len());
                    engine.submit(Command::HighlightReference { line: line.map(|i| RefLineKey::ALL[i]) });
                    engine.process();
                    prop_assert_eq!(engine.document(), &doc);
                    prop_assert_eq!(engine.history().undo_len(), undo);
                }
                Step::Preview(on) => {
                    if engine.interaction().mode == Mode::Pattern {
                        preview = on.then_some(Paper::A4);
                    }
                    engine.submit(Command::PreviewPrint { paper: on.then_some(Paper::A4), sizes: Box::default() });
                }
                Step::Drop(k, mm) => {
                    let curves: Vec<_> = engine.document().lines.curves().map(|c| c.id).collect();
                    if let Some(&curve) = curves.get(k % curves.len().max(1)) {
                        engine.submit(Command::Edit {
                            edit: Edit::SetCurveDrop { curve, mm: 200.0 * f64::from(mm) },
                            gesture: Some(gesture),
                        });
                        engine.submit(Command::EndGesture { gesture });
                    }
                }
                Step::Centre(k, back, kind) => {
                    let ids = engine.document().pieces.ids().to_vec();
                    if let Some(&piece) = ids.get(k % ids.len().max(1)) {
                        let curve = if back { mou_core::CurveId::CENTRE_BACK } else { mou_core::CurveId::CENTRE_FRONT };
                        let kind = [Some(CentreKind::Fold), Some(CentreKind::Seam), Some(CentreKind::Open), None][kind];
                        engine.submit(Command::Edit {
                            edit: Edit::SetEdgeCentre { edge: EdgeKey { piece, curve }, kind },
                            gesture: Some(gesture),
                        });
                        engine.submit(Command::EndGesture { gesture });
                    }
                }
                Step::Load(k) => {
                    engine.submit(Command::LoadDocument { json: GOLDEN[k].to_owned() });
                }
            }
            // Sometimes a frame between two steps, sometimes several steps in one.
            if k % 2 == 0 {
                engine.process();
            }
            update(&mut engine);
        }
        settle(&mut engine);
        let fresh = fresh_like(&mut engine, preview);
        let guide = engine.guide_view();
        prop_assert_eq!(guide, fresh.guide_view(), "{:?}", steps);
        // Why it does not print is said exactly when it does not, with its piece if any.
        prop_assert_eq!(guide.missing.is_none(), guide.printable, "{:?}", guide);
        if let Some(PrintMissing { why: PrintMissingWhy::Blocked { why }, piece, .. }) = guide.missing {
            prop_assert_eq!(piece, why.piece());
        }
    }
}
