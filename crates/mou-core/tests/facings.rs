//! The facings of the document on the pattern (M8, `docs/plans/M8-paramontura.md`, T3): one
//! choice with the waistband, where they come in the lists, their margins, where the garment
//! opens, why a line has none, the print of one size and of several, and the same table as a new
//! engine after any edit.
//!
//! The lengths on all the golden garments are in `facing_golden.rs`.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use glam::{DVec2, Vec3A};
use mou_core::scene::entry::Place;
use mou_core::{
    Closure, ClosureFrom, ClosureKind, Command, CurveId, EdgeKey, Edit, EditLabel, Engine,
    ExtraKind, FabricView, FacingProblem, FacingView, GestureId, Mode, NodeId, Paper,
    PatternEdgeKind, PatternView, SewingStepKind, Slit,
};
use mou_math::Ray;
use mou_pattern::facing::FacingEnd;
use proptest::prelude::*;

const WAIST: CurveId = CurveId(0);
const HEM: CurveId = CurveId(1);
const SIDE: CurveId = CurveId(2);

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

fn load(name: &str) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = open(json);
    engine.submit(Command::ApplySize {
        size: 44,
        gesture: GestureId(1),
    });
    settle(&mut engine);
    engine
}

fn edit_in(engine: &mut Engine, edit: Edit, gesture: Option<GestureId>) {
    engine.submit(Command::Edit { edit, gesture });
    settle(engine);
}

fn edit(engine: &mut Engine, edit: Edit) {
    edit_in(engine, edit, None);
}

fn face(engine: &mut Engine, curve: CurveId) -> FacingView {
    edit(
        engine,
        Edit::SetFacing {
            curve,
            mm: Some(60.0),
        },
    );
    shown(engine, curve)
}

fn band(engine: &mut Engine, curve: CurveId) {
    edit(
        engine,
        Edit::SetBand {
            curve,
            mm: Some(40.0),
        },
    );
}

fn zip(engine: &mut Engine, curve: CurveId) {
    edit(
        engine,
        Edit::SetClosure {
            curve,
            closure: Some(Closure {
                from: ClosureFrom::Start,
                mm: Some(200.0),
                kind: ClosureKind::Zip,
            }),
        },
    );
}

fn view(engine: &Engine) -> &PatternView {
    engine.scene().pattern.view()
}

fn shown(engine: &Engine, curve: CurveId) -> FacingView {
    let mut facings = view(engine).facings.iter();
    *facings.find(|f| f.curve == curve).expect("a facing")
}

fn json(engine: &Engine) -> String {
    serde_json::to_string(engine.document()).expect("a document")
}

/// The table and its geometry.
fn table(engine: &mut Engine) -> (PatternView, Vec<f32>) {
    settle(engine);
    let mut shown = view(engine).clone();
    shown.revision = 0;
    (shown, engine.pattern_geometry().to_vec())
}

/// The words of a print.
fn print(engine: &mut Engine, sizes: &[u32]) -> String {
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let pdf = engine.take_export();
    let why = engine.write_update_json().unwrap_or_default();
    assert!(pdf.starts_with(b"%PDF-"), "no PDF: {why}");
    let pages = pdf_read::read(&pdf).pages;
    let words: Vec<String> = pages.iter().flat_map(|p| p.texts.clone()).collect();
    words.join(" ")
}

/// At the waist the waistband and the facing are one choice: two edits of one gesture, which
/// `endGesture` closes, are one step of Annulla, either way.
#[test]
fn the_band_and_the_facing_change_places_in_one_step() {
    let mut engine = load("gonna-guidata");
    assert_eq!(view(&engine).faceable, [WAIST]);
    let set_band = |mm| Edit::SetBand { curve: WAIST, mm };
    let set_facing = |mm| Edit::SetFacing { curve: WAIST, mm };
    let there = [set_band(None), set_facing(Some(60.0))];
    let back = [set_facing(None), set_band(Some(40.0))];
    band(&mut engine, WAIST);
    // Still offered with a band on.
    assert_eq!(view(&engine).faceable, [WAIST]);
    for (gesture, edits) in [(7, there), (8, back)] {
        let before = (json(&engine), table(&mut engine));
        let steps = engine.history().undo_steps();
        let gesture = GestureId(gesture);
        for one in edits {
            edit_in(&mut engine, one, Some(gesture));
        }
        engine.submit(Command::EndGesture { gesture });
        let after = (json(&engine), table(&mut engine));
        assert_eq!(after.1.0.bands.len() + after.1.0.facings.len(), 1);
        assert_eq!(engine.history().undo_steps(), steps + 1);
        engine.submit(Command::Undo {});
        settle(&mut engine);
        assert_eq!(json(&engine), before.0);
        assert_eq!(table(&mut engine), before.1);
        engine.submit(Command::Redo {});
        settle(&mut engine);
        assert_eq!((json(&engine), table(&mut engine)), after);
    }
}

#[test]
fn a_facing_comes_after_the_pieces_and_before_the_bands() {
    let mut engine = load("corpetto-piega");
    let (neck, waist) = (CurveId(0), CurveId(4));
    let neck = *view(&engine)
        .faceable
        .iter()
        .find(|c| **c == neck)
        .expect("the neckline");
    let fabric = |e: &Engine| match view(e).fabric {
        Some(FabricView::Need { interfacing_mm, .. }) => interfacing_mm,
        _ => panic!("no fabric"),
    };
    assert_eq!(fabric(&engine), None);
    let edging = print(&mut engine, &[]);
    band(&mut engine, waist);
    let facing = face(&mut engine, neck);
    assert_eq!(facing.problem, None);
    assert_eq!(facing.at, Some(Place::Neckline));
    assert!(fabric(&engine).is_some_and(|mm| mm > 100.0 && mm < 1500.0));
    let view = view(&engine);
    assert_eq!(view.bands[0].problem, None);
    // Letters: the seams, the band, the facing.
    let seams = u32::try_from(view.seams.len()).expect("few");
    assert_eq!((view.bands[0].label, facing.label), (seams, seams + 1));
    let kinds: Vec<_> = view.extras.iter().map(|e| e.kind).collect();
    let of_facing = kinds.iter().filter(|k| **k == ExtraKind::Facing).count();
    assert!(of_facing > 0 && kinds[..of_facing].iter().all(|k| *k == ExtraKind::Facing));
    assert_eq!(kinds[of_facing..], [ExtraKind::Waistband]);
    for notch in &view.band_notches {
        assert_eq!(kinds[notch.extra as usize], ExtraKind::Waistband);
    }
    // Sewn after the seams and before the hem.
    let at = |kind| view.sewing.iter().position(|s| s.kind == kind);
    let last = |kind| view.sewing.iter().rposition(|s| s.kind == kind);
    let step = at(SewingStepKind::Facing).expect("a step");
    assert!(last(SewingStepKind::Seam) < Some(step));
    assert!(at(SewingStepKind::Hem).is_none_or(|hem| step < hem));
    // The strip on the bias is no longer said of the neckline, and the pieces are named.
    let said = print(&mut engine, &[]);
    assert!(said.contains("Paramontura scollo"), "{said}");
    let scollo = |s: &str| s.contains("Scollo:");
    assert!(scollo(&edging), "{edging}");
    assert!(!scollo(&said), "{said}");
}

/// The cut edges of the facing lie on those of the garment: the margin of the border and that of
/// the seam at the end, whatever the user chose.
#[test]
fn the_margins_are_those_of_the_garment() {
    let mut engine = load("corpetto-piega");
    let neck = CurveId(0);
    face(&mut engine, neck);
    let pattern = &engine.scene().pattern;
    let facing = &pattern.facings().facings()[0];
    let shown = view(&engine);
    let ids: Vec<_> = pattern.seam_pieces().collect();
    let edge = |piece: u32, edge: u32| {
        let mut all = shown.pieces.iter();
        let piece = all.find(|p| p.id == ids[piece as usize]).expect("a piece");
        &piece.edges[edge as usize]
    };
    let mut sewn = 0;
    for (k, (part, fit)) in facing.piece.parts.iter().zip(&facing.fits).enumerate() {
        let border = facing.piece.edges_of(k).iter();
        let border = border.map(|e| edge(e.piece, e.edge).allowance_mm);
        assert_eq!(border.reduce(f64::max), Some(fit.margins_mm[0]));
        for (end, at) in part.ends.iter().zip([3, 1]) {
            match end {
                FacingEnd::Sewn { seam } => {
                    let sides = pattern.seams().seams[*seam as usize].sides;
                    let side = sides
                        .iter()
                        .find(|s| s.piece == part.piece)
                        .expect("a side");
                    let mm = edge(side.piece, side.edge).allowance_mm;
                    assert_eq!(mm, fit.margins_mm[at]);
                    sewn += 1;
                }
                FacingEnd::Fold => assert_eq!(fit.margins_mm[at], 0.0),
                FacingEnd::Turned => assert_eq!(fit.margins_mm[at], 10.0),
            }
        }
        assert_eq!(fit.margins_mm[2], 0.0);
    }
    assert!(sewn > 0);
}

/// Sewn right sides together, a facing is the mirror image of the garment: turned over, the edge
/// sewn and the two ends lie on those of the garment. A part cut twice, one mirrored, or on the
/// fold has its mirror image too, and is drawn as the garment; one cut once is drawn mirrored.
#[test]
fn a_facing_turned_over_lies_on_the_garment() {
    /// From `p` to the line `line`, mm.
    fn far(p: DVec2, line: &[DVec2]) -> f64 {
        let to = |w: &[DVec2]| {
            let along = w[1] - w[0];
            let t = (p - w[0]).dot(along) / along.length_squared().max(1e-12);
            p.distance(w[0] + along * t.clamp(0.0, 1.0))
        };
        line.windows(2).map(to).fold(f64::INFINITY, f64::min)
    }
    let mut checked = [0; 2];
    for (name, once) in [("abito-monospalla", true), ("corpetto-piega", false)] {
        let mut engine = load(name);
        for curve in view(&engine).faceable.clone() {
            face(&mut engine, curve);
        }
        let pattern = &engine.scene().pattern;
        let ids: Vec<_> = pattern.seam_pieces().collect();
        let set = pattern.facings();
        for cut in set.parts() {
            let facing = &set.facings()[cut.facing as usize].piece;
            let part = &facing.parts[cut.part as usize];
            // Beyond a dart the garment is not flat.
            if !part.darts.is_empty() {
                continue;
            }
            assert_eq!(cut.print().mirrored_pair || cut.fold().is_some(), !once);
            let mut pieces = view(&engine).pieces.iter();
            let garment = pieces.find(|p| p.id == ids[cut.of as usize]);
            let garment = garment.expect("a piece");
            let points = |span: mou_core::Span| -> Vec<DVec2> {
                let from = 2 * span.offset as usize;
                let to = from + 2 * span.count as usize;
                let xy = engine.pattern_geometry()[from..to].chunks(2);
                xy.map(|p| DVec2::new(p[0].into(), p[1].into())).collect()
            };
            let outline = points(garment.outline);
            let edges = facing.edges_of(cut.part as usize);
            let at = |e: &mou_pattern::rings::RingEdge| points(garment.edges[e.edge as usize].span);
            let first = at(edges.first().expect("an edge"))[0];
            let last = *at(edges.last().expect("an edge")).last().expect("a point");
            // The points of edge `k`, turned over or not, with the sewn edge on the border.
            let laid = |k: usize, over: bool| -> Vec<DVec2> {
                let of = |k: usize| {
                    let line = &cut.piece.edges[k].line;
                    let all = &cut.piece.points[line.start as usize..line.end as usize];
                    let turn = |p: &DVec2| if over { DVec2::new(-p.x, p.y) } else { *p };
                    all.iter().map(turn).collect::<Vec<_>>()
                };
                let sewn = of(0);
                // Turned over it runs the other way.
                let shift = if over { last } else { first } - sewn[0];
                of(k).into_iter().map(|p| p + shift).collect()
            };
            let worst = |over: bool| {
                let all = [0, 1, 3].into_iter().flat_map(|k| laid(k, over));
                all.map(|p| far(p, &outline)).fold(0.0, f64::max)
            };
            let what = format!("{name} {}", cut.name);
            assert!(worst(once) <= 0.01, "{what}: {}", worst(once));
            assert!(worst(!once) > 1.0, "{what}: {}", worst(!once));
            // The two ends of the sewn edge are those of the border.
            let sewn = laid(0, once);
            let end = if once { first } else { last };
            assert!(sewn[sewn.len() - 1].distance(end) <= 0.01, "{what}");
            // Still a piece like the others: its cut line round it, the name and the grain in.
            // (to the grid of that line).
            let [low, high] = cut.cut.bbox;
            let (low, high) = (low - DVec2::splat(0.01), high + DVec2::splat(0.01));
            for p in cut.piece.points.iter().chain(&cut.piece.grain) {
                assert!(p.cmpge(low).all() && p.cmple(high).all(), "{what}");
            }
            assert!(cut.piece.grain[0].y > cut.piece.grain[1].y, "{what}");
            checked[usize::from(once)] += 1;
        }
    }
    assert!(checked.iter().all(|n| *n >= 2), "{checked:?}");
}

/// A border the user gave no margin has 10 mm with a facing, on the garment and on the facing, as
/// if they had been asked; the document keeps its 0, and without the facing they are gone.
#[test]
fn a_faced_border_has_a_margin() {
    let neck = CurveId(0);
    let with = |mm: f64| {
        let mut engine = load("corpetto-piega");
        for piece in view(&engine).pieces.clone() {
            let edge = EdgeKey {
                piece: piece.id,
                curve: neck,
            };
            edit(&mut engine, Edit::SetEdgeAllowance { edge, mm: Some(mm) });
        }
        engine
    };
    let mut none = with(0.0);
    let (document, bare) = (json(&none), table(&mut none));
    let margins = |e: &Engine| -> Vec<f64> {
        let edges = view(e).pieces.iter().flat_map(|p| &p.edges);
        let edges = edges.filter(|e| e.curve == neck);
        edges.map(|e| e.allowance_mm).collect()
    };
    assert_eq!(margins(&none), [0.0; 2]);
    face(&mut none, neck);
    assert_eq!(margins(&none), [10.0; 2]);
    let facing = &none.scene().pattern.facings().facings()[0];
    for fit in &facing.fits {
        assert_eq!(fit.margins_mm[..1], [10.0]);
    }
    let mut ten = with(10.0);
    face(&mut ten, neck);
    assert_eq!(table(&mut none), table(&mut ten));
    // More than that is as asked.
    let mut wide = with(15.0);
    face(&mut wide, neck);
    assert_eq!(margins(&wide), [15.0; 2]);
    edit(
        &mut none,
        Edit::SetFacing {
            curve: neck,
            mm: None,
        },
    );
    assert_eq!(json(&none), document);
    assert_eq!(table(&mut none), bare);
}

/// At the corners, whatever the margins beside the border: with a facing a border without margin
/// is cut as one of 10 mm with it, and nothing is refused.
#[test]
fn the_corners_of_a_faced_border_are_those_of_its_margin() {
    let neck = CurveId(0);
    let cut_lines = |beside: f64, border: f64, faced: bool| {
        let mut engine = load("corpetto-piega");
        for piece in view(&engine).pieces.clone() {
            for e in &piece.edges {
                let mm = if e.curve == neck { border } else { beside };
                let edge = EdgeKey {
                    piece: piece.id,
                    curve: e.curve,
                };
                if !matches!(e.kind, PatternEdgeKind::Fold | PatternEdgeKind::Dart) {
                    edit(&mut engine, Edit::SetEdgeAllowance { edge, mm: Some(mm) });
                }
            }
        }
        if faced {
            face(&mut engine, neck);
        }
        let lines = view(&engine).pieces.iter().map(|p| {
            assert_eq!(p.refused, None, "{beside} {border}");
            let from = 2 * p.cut_line.offset as usize;
            engine.pattern_geometry()[from..from + 2 * p.cut_line.count as usize].to_vec()
        });
        lines.collect::<Vec<_>>()
    };
    for beside in [0.0, 5.0, 30.0] {
        let faced = cut_lines(beside, 0.0, true);
        assert_eq!(faced, cut_lines(beside, 10.0, true), "{beside}");
        assert_ne!(faced, cut_lines(beside, 0.0, false), "{beside}");
    }
}

/// A zip that reaches the border ends the facing there; in a side seam, which the garment has
/// twice, on the left only.
#[test]
fn a_facing_is_turned_back_beside_the_zip() {
    for (curve, left_only) in [(SIDE, true), (CurveId::CENTRE_BACK, false)] {
        let mut engine = load("gonna-guidata");
        zip(&mut engine, curve);
        let closure = &view(&engine).closures[0];
        assert_eq!(closure.problem, None, "{curve:?}");
        assert!(closure.reaches.contains(&true), "{curve:?}");
        assert!(face(&mut engine, WAIST).turned, "{curve:?}");
        let facing = &engine.scene().pattern.facings().facings()[0];
        let mut turned = Vec::new();
        for (part, fit) in facing.piece.parts.iter().zip(&facing.fits) {
            let ends = part.ends.iter().zip(fit.left_only);
            turned.extend(
                ends.filter(|(e, _)| **e == FacingEnd::Turned)
                    .map(|(_, l)| l),
            );
        }
        assert!(!turned.is_empty(), "{curve:?}");
        assert!(turned.iter().all(|l| *l == left_only), "{curve:?}");
    }
}

#[test]
fn why_a_line_has_no_facing() {
    // The band wins, whoever came first.
    let mut skirt = load("gonna-guidata");
    assert_eq!(face(&mut skirt, WAIST).problem, None);
    band(&mut skirt, WAIST);
    assert_eq!(shown(&skirt, WAIST).problem, Some(FacingProblem::Band));
    assert_eq!(view(&skirt).bands[0].problem, None);
    let extras = view(&skirt).extras.iter();
    assert_eq!(extras.filter(|e| e.kind == ExtraKind::Facing).count(), 0);
    // A slit starts from the hem.
    let slit = Slit {
        from: ClosureFrom::End,
        mm: 150.0,
    };
    let mut skirt = load("gonna-guidata");
    for from in [ClosureFrom::End, ClosureFrom::Start] {
        edit(
            &mut skirt,
            Edit::SetSlit {
                curve: SIDE,
                slit: Some(Slit { from, ..slit }),
            },
        );
        if view(&skirt).slits.iter().any(|s| s.problem.is_none()) {
            break;
        }
    }
    assert_eq!(face(&mut skirt, HEM).problem, Some(FacingProblem::Slit));
    // The waist of a dress is sewn; the bottom of a sleeve is gathered;
    // half a garment has none.
    assert_eq!(
        face(&mut load("abito"), CurveId(4)).problem,
        Some(FacingProblem::Sewn)
    );
    let mut half = load("gonna");
    assert_eq!(view(&half).faceable, []);
    // Its waist, its centres and its hem are one border, which goes round nothing.
    let closed = Some(FacingProblem::NotClosed);
    assert_eq!(face(&mut half, WAIST).problem, closed);
    let mut half = load("corpetto");
    for curve in [CurveId(0), CurveId(2)] {
        assert_eq!(face(&mut half, curve).problem, closed, "{curve:?}");
    }
    // A hem is turned up.
    for (name, hem) in [("gonna-guidata", HEM), ("corpetto-piega", CurveId(4))] {
        let mut engine = load(name);
        let bare = table(&mut engine);
        let why = face(&mut engine, hem).problem;
        assert_eq!(why, Some(FacingProblem::Shape), "{name}");
        assert_eq!(view(&engine).sewing, bare.0.sewing, "{name}");
        assert_eq!(view(&engine).extras, [], "{name}");
    }
    let mut sleeve = load("corpetto-manica");
    let gathered = (0..24).filter(|&c| {
        edit(
            &mut sleeve,
            Edit::SetFacing {
                curve: CurveId(c),
                mm: Some(60.0),
            },
        );
        let facings = view(&sleeve).facings.iter();
        let own = facings.clone().find(|f| f.curve == CurveId(c));
        own.is_some_and(|f| f.problem == Some(FacingProblem::Gathered))
    });
    assert_eq!(gathered.count(), 1);
}

/// Moves the neck of the bodice along the shoulder by `share` of it: what is left is the ends of
/// the facings of the neckline and of the armhole, half each.
fn strap(share: f32) -> Engine {
    let mut engine = load("corpetto-piega");
    let at = |engine: &Engine, id: u32| {
        let body = &engine.scene().body;
        let node = engine.document().lines.node(NodeId(id)).expect("a node");
        let surface = body.surface();
        let point = body.surface_point(node).expect("on the body");
        point.position(surface.topo, surface.pos)
    };
    let (neck, tip) = (at(&engine, 1), at(&engine, 3));
    // The end of the neckline, and the dart halfway of what is left.
    for (id, share) in [(1, share), (10, f32::midpoint(share, 1.0))] {
        let mut from = neck.lerp(tip, share);
        from.y += 500.0;
        let ray = Ray::new(from, Vec3A::NEG_Y);
        let hit = engine.scene().body.raycast(&ray, f32::INFINITY);
        let at = mou_core::scene::anchor(hit.expect("the shoulder").point);
        let id = NodeId(id);
        let moved = engine.apply_line_edit(Edit::MoveNode { id, at }, None, EditLabel::MoveNode);
        moved.expect("a node of the bodice");
    }
    settle(&mut engine);
    engine
}

/// Half a strap has room for a facing at some sizes only: those without say why, and do not nest
/// with the others, which print.
#[test]
fn sizes_with_and_without_a_facing_do_not_nest() {
    let mut engine = strap(0.5);
    let neck = CurveId(0);
    for (size, problem) in [(38, Some(FacingProblem::Narrow)), (44, None), (54, None)] {
        engine.submit(Command::ApplySize {
            size,
            gesture: GestureId(1),
        });
        settle(&mut engine);
        assert_eq!(face(&mut engine, neck).problem, problem, "{size}");
    }
    engine.submit(Command::CheckSizes {});
    settle(&mut engine);
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::new(vec![38, 44, 54]),
    });
    engine.process();
    assert_eq!(engine.take_export(), [0_u8; 0]);
    let update = engine.write_update_json().expect("the refusal");
    assert!(
        update.contains(r#"{"type":"structure","size":38,"with":54,"piece":null,"goes":[]}"#),
        "{update}"
    );
    assert!(print(&mut engine, &[44, 54]).contains("Paramontura scollo"));
}

/// One size and several nested: the sizes have the same parts.
#[test]
fn a_facing_is_printed_alone_and_nested() {
    let mut engine = load("corpetto-piega");
    for curve in view(&engine).faceable.clone() {
        face(&mut engine, curve);
    }
    for paper_sizes in [&[][..], &[38, 44, 54]] {
        if !paper_sizes.is_empty() {
            engine.submit(Command::CheckSizes {});
            settle(&mut engine);
        }
        let said = print(&mut engine, paper_sizes);
        for name in ["scollo", "giro manica"] {
            assert!(said.contains(&format!("Paramontura {name}")), "{said}");
        }
    }
}

fn walk() -> impl Strategy<Value = Edit> {
    let width =
        prop_oneof![1 => Just(None), 4 => (6..=16_u32).prop_map(|k| Some(f64::from(5 * k)))];
    let height = proptest::option::of((4..=16_u32).prop_map(|k| f64::from(5 * k)));
    let zip = proptest::option::of((any::<bool>(), 1..60_u32));
    prop_oneof![
        4 => (0..3_u32, width).prop_map(|(c, mm)| Edit::SetFacing { curve: CurveId(c), mm }),
        2 => (0..2_u32, height).prop_map(|(c, mm)| Edit::SetBand { curve: CurveId(c), mm }),
        2 => (prop_oneof![Just(2), Just(CurveId::CENTRE_BACK.0)], zip).prop_map(|(c, zip)| {
            Edit::SetClosure {
                curve: CurveId(c),
                closure: zip.map(|(end, k)| Closure {
                    from: if end { ClosureFrom::End } else { ClosureFrom::Start },
                    mm: Some(f64::from(k) * 10.0),
                    kind: ClosureKind::Zip,
                }),
            }
        }),
        1 => (0..2_u32, 0..30_u32).prop_map(|(c, k)| Edit::SetCurveDrop {
            curve: CurveId(c),
            mm: f64::from(k) * 10.0,
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 12,
        ..ProptestConfig::default()
    })]

    /// After any edits the table is that of a new engine with the same document, to the bit; all
    /// undone, the one of the start.
    #[test]
    fn any_walk_gives_the_table_of_a_new_engine(
        steps in proptest::collection::vec(walk(), 1..7),
    ) {
        let mut engine = load("gonna-guidata");
        let start = (engine.document().clone(), table(&mut engine));
        let mut done = 0;
        for step in steps {
            let before = engine.history().undo_steps();
            edit(&mut engine, step);
            done += engine.history().undo_steps() - before;
            let mut fresh = open(json(&engine));
            prop_assert_eq!(&table(&mut fresh), &table(&mut engine));
        }
        for _ in 0..done {
            engine.submit(Command::Undo {});
        }
        prop_assert_eq!(&table(&mut engine), &start.1);
        prop_assert_eq!(engine.document(), &start.0);
    }
}
