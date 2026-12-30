//! From a sketch to the edits (M6-T04, `Engine::plan_sketch`).
//!
//! - `tests/sketches/*.json` are what `examples/make_sketches.rs` writes, and read back as
//!   the same answers;
//! - each of them, planned and applied on a new engine, gives a garment within the tolerances
//!   of the golden ones (`golden.rs`): as many pieces and seams as its golden garment, every piece
//!   flattened with no warning (the notes `snug` and `loose` allowed), the state of the sizes
//!   `ok`, every seam under 1 mm, at the sizes 38, 44 and 54; a wheel turns as asked;
//! - the plan is made only of edits that exist, with the ids of a new document, and two lines
//!   that name the same point share its node (M6-D3);
//! - the problems of the checks on the body (classes 3 to 5 of `docs/plans/M6.md` §5) are
//!   found where the sketch has them, and the document is not touched.

#[allow(dead_code)]
#[path = "../examples/make_sketches.rs"]
mod make_sketches;

use make_sketches::make_golden::{GOLDEN_SIZE, apply_size, engine_at_golden_size, golden_dir};
use make_sketches::{SKETCHES, answer, answer_json, sketches_dir};
use mou_core::sketch::{
    Along, DartTarget, HemLevel, HemTo, LineFault, PointAt, Sketch, SketchLine, SketchList,
    SketchPlace, SketchProblem, SketchSide, Wheel, parse_answer,
};
use mou_core::{
    Command, Edit, EditLabel, Engine, FlattenIssueKind, LandmarkKey, Mode, RefLineKey, SizeState,
    SketchPlan,
};

/// The sizes every garment is checked at, as `golden.rs`.
const SIZES: [u32; 3] = [38, 44, 54];
/// A seam whose sides differ by this much or more cannot be sewn, mm (as `golden.rs`).
const SEAM_TOL_MM: f64 = 1.0;
/// The turn of a skirt against what its sketch asks, degrees (as `one_shoulder.rs`).
const WHEEL_TOL_DEG: f64 = 0.05;
/// The stamp of the first change of size of a test.
const FIRST_STAMP: u32 = 400;

fn sketch_of(name: &str) -> Sketch {
    answer(name).sketch.expect("a sketch")
}

/// `sketch` planned and applied on a new engine at the golden size, settled in the pattern
/// mode.
fn drawn(sketch: &Sketch) -> (Engine, SketchPlan) {
    let mut engine = engine_at_golden_size();
    let plan = engine.plan_sketch(sketch).expect("the sketch is planned");
    for edit in &plan.edits {
        engine
            .apply_line_edit(edit.clone(), None, EditLabel::DrawLine)
            .unwrap_or_else(|e| panic!("{edit:?} refused: {e:?}"));
    }
    engine.update_graph();
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    (engine, plan)
}

fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
}

/// The pieces and the seams of the golden garment `name` at `size` (`expected.json`).
fn golden_counts(name: &str, size: u32) -> (usize, usize) {
    let path = golden_dir().join(name).join("expected.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let expected: serde_json::Value = serde_json::from_str(&text).expect("the numbers");
    let numbers = &expected["sizes"][size.to_string()];
    let pieces = numbers["pieces"].as_array().expect("pieces").len();
    let seams = numbers["seams"].as_u64().expect("seams");
    (pieces, usize::try_from(seams).expect("a count"))
}

/// What keeps the garment on `engine` out of the tolerances of the golden ones, into `bad`.
fn check(
    engine: &Engine,
    sketch: &Sketch,
    (pieces, seams): (usize, usize),
    what: &str,
    bad: &mut Vec<String>,
) {
    let scene = engine.scene();
    let doc = engine.document();
    let state = scene.pattern.print_state(&scene.pieces, &doc.pieces);
    if state != Some(SizeState::Ok) {
        bad.push(format!("{what}: state {state:?}"));
    }
    let view = scene.pattern.view();
    if view.pieces.len() != pieces {
        bad.push(format!(
            "{what}: {} pieces, the golden one {pieces}",
            view.pieces.len()
        ));
    }
    if view.seams.len() != seams {
        bad.push(format!(
            "{what}: {} seams, the golden one {seams}",
            view.seams.len()
        ));
    }
    for (k, seam) in view.seams.iter().enumerate() {
        let sewn = seam.sewn_mm[1] - seam.sewn_mm[0];
        let printed = seam.diff_mm.unwrap_or(0.0);
        if sewn.abs() >= SEAM_TOL_MM || printed.abs() >= SEAM_TOL_MM {
            bad.push(format!(
                "{what}: seam {k} differs by {sewn:.3} mm as sewn, {printed:.3} printed"
            ));
        }
    }
    let wheel = sketch.hems.iter().find_map(|h| h.wheel);
    for piece in &view.pieces {
        if let Some(refused) = piece.refused {
            bad.push(format!("{what} piece {:?}: refused, {refused:?}", piece.id));
        }
        match piece.issue {
            None | Some(FlattenIssueKind::Snug | FlattenIssueKind::Loose) => {}
            Some(issue) => bad.push(format!("{what} piece {:?}: {issue:?}", piece.id)),
        }
        if let Some(wheel) = wheel {
            let asked = match wheel {
                mou_core::sketch::Wheel::Quarter => 90.0,
                mou_core::sketch::Wheel::Half => 180.0,
                mou_core::sketch::Wheel::ThreeQuarters => 270.0,
                mou_core::sketch::Wheel::Full => 360.0,
            };
            for edge in piece.edges.iter().filter(|e| e.hem) {
                if (edge.wheel_deg - asked).abs() > WHEEL_TOL_DEG {
                    bad.push(format!(
                        "{what} piece {:?}: the skirt turns {:.3}°, asked {asked}°",
                        piece.id, edge.wheel_deg
                    ));
                }
            }
        }
    }
}

#[test]
fn the_files_are_what_the_generator_writes() {
    for name in SKETCHES {
        let path = sketches_dir().join(format!("{name}.json"));
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let answer = answer(name);
        assert!(
            answer_json(&answer) == text,
            "tests/sketches/{name}.json differs from the generator; \
             run `cargo run -p mou-core --release --example make_sketches`"
        );
        assert_eq!(parse_answer(&text), Ok(answer), "{name}");
    }
}

/// Every sketch gives a garment within the tolerances of its golden one, at three sizes.
#[test]
fn the_sketches_give_the_golden_garments() {
    let mut bad = Vec::new();
    for name in SKETCHES {
        let sketch = sketch_of(name);
        let (mut engine, plan) = drawn(&sketch);
        assert_eq!(plan.pieces.len(), sketch.pieces.len(), "{name}");
        for (stamp, size) in (FIRST_STAMP..).zip(SIZES) {
            if size != GOLDEN_SIZE {
                apply_size(&mut engine, size, stamp);
                settle(&mut engine);
            }
            check(
                &engine,
                &sketch,
                golden_counts(name, size),
                &format!("{name} {size}"),
                &mut bad,
            );
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The plan holds only edits a user's gestures make, with the ids of a new document; the
/// lines that name one point share its node (M6-D3), and a traced line passes through the
/// points of the sketch on its reference (M6-T01).
#[test]
fn the_plan_is_made_of_edits_and_shares_nodes() {
    let sketch = sketch_of("abito-monospalla");
    let mut engine = engine_at_golden_size();
    let before = engine.document().clone();
    let plan = engine.plan_sketch(&sketch).expect("planned");
    assert_eq!(
        *engine.document(),
        before,
        "planning does not touch the document"
    );
    for edit in &plan.edits {
        assert!(
            matches!(
                edit,
                Edit::SetSymmetry { .. }
                    | Edit::AddNode { .. }
                    | Edit::AddCurve { .. }
                    | Edit::AddPiece { .. }
                    | Edit::SetPieceCopies { .. }
                    | Edit::SetCurveDrop { .. }
                    | Edit::SetHemFan { .. }
                    | Edit::SetEdgeCentre { .. }
                    | Edit::SetEase { .. }
            ),
            "{edit:?}"
        );
    }
    assert_eq!(plan.lines.len(), sketch.lines.len());
    assert_eq!(plan.darts.len(), sketch.darts.len());
    let curve_nodes = |id| {
        plan.edits
            .iter()
            .find_map(|e| match e {
                Edit::AddCurve { id: c, nodes, .. } if *c == id => Some(nodes.clone()),
                _ => None,
            })
            .expect("the line is added")
    };
    let line = |id: &str| {
        let k = sketch
            .lines
            .iter()
            .position(|l| l.id() == id)
            .expect("a line");
        curve_nodes(plan.lines[k])
    };
    let node = |id: &str| {
        let k = sketch
            .points
            .iter()
            .position(|p| p.id == id)
            .expect("a point");
        plan.points[k].expect("a node")
    };
    // The strap is the shoulder seam's and both necklines'; the right underarm both
    // necklines' and the right side's.
    for l in ["shoulderSeam", "necklineF", "necklineB"] {
        assert!(line(l).contains(&node("strap")), "{l}");
    }
    for l in ["necklineF", "necklineB", "sideR"] {
        assert!(line(l).contains(&node("underarmR")), "{l}");
    }
    // The waist, traced whole, passes through the mouths of the four darts and both sides;
    // the left side through the mouth of its dart. A closed line.
    let waist = line("waist");
    assert_eq!(waist.first(), waist.last());
    for p in [
        "frontDartL",
        "waistSideL",
        "backDartL",
        "backDartR",
        "waistSideR",
        "frontDartR",
    ] {
        assert!(waist.contains(&node(p)), "the waist through {p}");
    }
    assert!(line("sideL").contains(&node("sideDartL")));
    // Each dart starts at the node of its mouth.
    for (k, dart) in sketch.darts.iter().enumerate() {
        assert_eq!(curve_nodes(plan.darts[k])[0], node(&dart.from));
    }
    // Points no line passes through have no node.
    assert_eq!(
        plan.points[sketch.points.iter().position(|p| p.id == "bladeL").unwrap()],
        None
    );
    // Applied, the edits are accepted one by one, and the same plan comes again.
    let again = engine.plan_sketch(&sketch).expect("planned");
    assert_eq!(again, plan, "the same body gives the same plan");
}

// ---------------------------------------------------------------------------------------
// Problems.

const fn at(list: SketchList, index: u32) -> SketchPlace {
    SketchPlace { list, index }
}

fn planned(sketch: &Sketch) -> Result<SketchPlan, SketchProblem> {
    engine_at_golden_size().plan_sketch(sketch)
}

fn point_index(sketch: &Sketch, id: &str) -> usize {
    sketch
        .points
        .iter()
        .position(|p| p.id == id)
        .expect("a point")
}

fn line_index(sketch: &Sketch, id: &str) -> usize {
    sketch
        .lines
        .iter()
        .position(|l| l.id() == id)
        .expect("a line")
}

#[test]
fn points_off_the_body_or_out_of_reach() {
    // An `onLine` whose landmark is not on its line.
    let mut s = sketch_of("gonna");
    let k = point_index(&s, "dart");
    s.points[k].at = PointAt::OnLine {
        line: RefLineKey::Waist,
        from: LandmarkKey::NeckFront,
        to: LandmarkKey::WaistBack,
        t: 0.5,
    };
    assert_eq!(
        planned(&s),
        Err(SketchProblem::OffBody {
            at: at(SketchList::Points, 6)
        })
    );
    // Two lines that never meet.
    let mut s = sketch_of("gonna");
    let k = point_index(&s, "hipsSide");
    s.points[k].at = PointAt::Cross {
        a: RefLineKey::Hips,
        b: RefLineKey::Waist,
    };
    assert_eq!(
        planned(&s),
        Err(SketchProblem::OffBody {
            at: at(SketchList::Points, 4)
        })
    );
    // A point along a taut line past its end.
    let mut s = sketch_of("gonna");
    let k = point_index(&s, "inFront");
    s.points[k].at = PointAt::Toward {
        from: "waistFront".into(),
        to: "hipsSide".into(),
        along: Along::Mm { mm: 1400 },
    };
    assert_eq!(
        planned(&s),
        Err(SketchProblem::Unreachable {
            at: at(SketchList::Points, 8)
        })
    );
    // A dart that stops before it starts.
    let mut s = sketch_of("gonna");
    s.darts[0].stop_mm = 300;
    assert_eq!(
        planned(&s),
        Err(SketchProblem::Unreachable {
            at: at(SketchList::Darts, 0)
        })
    );
}

/// The pairs of reference lines that meet (review M6-a-1 M3): each once, so a `cross` has no
/// side and takes its two lines in either order.
const MEETING: [(RefLineKey, RefLineKey); 25] = {
    use RefLineKey as R;
    [
        (R::CenterFront, R::CenterBack),
        (R::CenterFront, R::Bust),
        (R::CenterFront, R::Underbust),
        (R::CenterFront, R::Waist),
        (R::CenterFront, R::Hips),
        (R::CenterFront, R::NeckBase),
        (R::CenterBack, R::Bust),
        (R::CenterBack, R::Underbust),
        (R::CenterBack, R::Waist),
        (R::CenterBack, R::Hips),
        (R::CenterBack, R::NeckBase),
        (R::Bust, R::SideL),
        (R::Bust, R::SideR),
        (R::Underbust, R::SideL),
        (R::Underbust, R::SideR),
        (R::Waist, R::SideL),
        (R::Waist, R::SideR),
        (R::Hips, R::SideL),
        (R::Hips, R::SideR),
        (R::SideL, R::ArmholeL),
        (R::SideR, R::ArmholeR),
        (R::ShoulderLineL, R::NeckBase),
        (R::ShoulderLineL, R::ArmholeL),
        (R::ShoulderLineR, R::NeckBase),
        (R::ShoulderLineR, R::ArmholeR),
    ]
};

/// Distance from `p` to the reference line `key` of the body of `engine`, mm.
#[allow(clippy::many_single_char_names)]
fn ref_distance(engine: &Engine, key: RefLineKey, p: glam::Vec3A) -> f32 {
    let line = engine.scene().body.ref_line(key);
    let n = line.points.len();
    let segments = if line.closed { n } else { n.saturating_sub(1) };
    (0..segments)
        .map(|i| {
            let (a, b) = (line.points[i], line.points[(i + 1) % n]);
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
            (a + ab * t).distance(p)
        })
        .fold(f32::INFINITY, f32::min)
}

/// Every ordered pair of the reference lines at the nine sizes (review M6-a-1 M3): a
/// `cross` of two lines that meet is planned in both orders, at the same place on both
/// lines; of two that do not, it is `offBody`.
#[test]
fn every_crossing_in_both_orders_at_the_nine_sizes() {
    let mut engine = engine_at_golden_size();
    let mut bad = Vec::new();
    for (n, size) in (38..=54).step_by(2).enumerate() {
        apply_size(
            &mut engine,
            size,
            FIRST_STAMP + 100 + u32::try_from(n).expect("few"),
        );
        for a in RefLineKey::ALL {
            for b in RefLineKey::ALL {
                if a == b {
                    continue;
                }
                let meets = MEETING.contains(&(a, b)) || MEETING.contains(&(b, a));
                let sketch = Sketch {
                    symmetric: false,
                    ease_mm: 0,
                    points: vec![mou_core::sketch::SketchPoint {
                        id: "x".into(),
                        at: PointAt::Cross { a, b },
                    }],
                    lines: Vec::new(),
                    darts: Vec::new(),
                    pieces: Vec::new(),
                    hems: Vec::new(),
                    centres: Vec::new(),
                };
                let planned = engine.plan_sketch(&sketch);
                if !meets {
                    if planned
                        != Err(SketchProblem::OffBody {
                            at: at(SketchList::Points, 0),
                        })
                    {
                        bad.push(format!("{size} {a:?} x {b:?}: {planned:?}, not offBody"));
                    }
                    continue;
                }
                if let Err(problem) = planned {
                    bad.push(format!("{size} {a:?} x {b:?}: {problem:?}"));
                    continue;
                }
                let body = &engine.scene().body;
                let surface = body.surface();
                let at_crossing = |a: RefLineKey, b: RefLineKey| {
                    body.placer()
                        .crossing(a.to_mesh()?, b.to_mesh()?, mou_mesh::body::Half::Any)
                        .map(|p| p.position(surface.topo, surface.pos))
                };
                let (Some(p), Some(q)) = (at_crossing(a, b), at_crossing(b, a)) else {
                    bad.push(format!("{size} {a:?} x {b:?}: no crossing"));
                    continue;
                };
                let (da, db) = (ref_distance(&engine, a, p), ref_distance(&engine, b, p));
                if da > 0.1 || db > 1.2 {
                    bad.push(format!("{size} {a:?} x {b:?}: {da:.2} and {db:.2} mm off"));
                }
                if p.distance(q) > 2.5 {
                    bad.push(format!(
                        "{size} {a:?} x {b:?}: {:.2} mm from the other order",
                        p.distance(q)
                    ));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn the_right_half_with_the_mirror() {
    // A landmark of the right half.
    let mut s = sketch_of("gonna-piega");
    let k = point_index(&s, "waistSide");
    s.points[k].at = PointAt::Landmark {
        key: LandmarkKey::WaistSideR,
    };
    assert_eq!(
        planned(&s),
        Err(SketchProblem::RightSide {
            at: at(SketchList::Points, 1)
        })
    );
    // A reference of the right half traced.
    let mut s = sketch_of("gonna-piega");
    let k = line_index(&s, "side");
    s.lines[k] = SketchLine::Trace {
        id: "side".into(),
        line: RefLineKey::SideR,
        from: None,
        to: None,
    };
    assert_eq!(
        planned(&s),
        Err(SketchProblem::RightSide {
            at: at(SketchList::Lines, u32::try_from(k).unwrap())
        })
    );
    // Without the mirror the same landmark is fine as a point.
    let mut s = sketch_of("abito-monospalla");
    s.symmetric = true;
    assert!(matches!(planned(&s), Err(SketchProblem::RightSide { .. })));
}

#[test]
fn lines_that_cannot_be_drawn_or_overlap() {
    // An end of a traced line off its reference.
    let mut s = sketch_of("gonna");
    let k = line_index(&s, "side");
    s.lines[k] = SketchLine::Trace {
        id: "side".into(),
        line: RefLineKey::SideL,
        from: Some("waistSide".into()),
        to: Some("hipsBack".into()),
    };
    assert_eq!(
        planned(&s),
        Err(SketchProblem::LineInvalid {
            at: at(SketchList::Lines, u32::try_from(k).unwrap()),
            what: LineFault::EndOffLine,
        })
    );
    // The centre front traced with the mirror on: the middle line is there already.
    let mut s = sketch_of("gonna-piega");
    s.lines.push(SketchLine::Trace {
        id: "centreFront".into(),
        line: RefLineKey::CenterFront,
        from: Some("waistFront".into()),
        to: Some("hipsFront".into()),
    });
    assert_eq!(
        planned(&s),
        Err(SketchProblem::Overlaps {
            at: at(SketchList::Lines, 3),
            with: None,
        })
    );
    // A taut line along the waist, over the traced waist.
    let mut s = sketch_of("gonna");
    s.lines.push(SketchLine::Taut {
        id: "again".into(),
        through: vec!["waistSide".into(), "dart".into()],
    });
    assert!(matches!(
        planned(&s),
        Err(SketchProblem::Overlaps {
            at: SketchPlace {
                list: SketchList::Lines,
                index: 5
            },
            with: Some(_)
        })
    ));
    // A dart from a point no line passes through.
    let mut s = sketch_of("gonna");
    s.darts[0].from = "inBack".into();
    s.darts[0].toward = DartTarget::Point {
        point: "dartBelow".into(),
    };
    s.darts[0].stop_mm = 10;
    assert_eq!(
        planned(&s),
        Err(SketchProblem::LineInvalid {
            at: at(SketchList::Darts, 0),
            what: LineFault::DartFree,
        })
    );
}

#[test]
fn pieces_hems_and_centres() {
    // A piece inside on a line.
    let mut s = sketch_of("gonna");
    s.pieces[1].inside = "dart".into();
    assert_eq!(
        planned(&s),
        Err(SketchProblem::PieceOpen {
            at: at(SketchList::Pieces, 1)
        })
    );
    // Two pieces at one point.
    let mut s = sketch_of("gonna");
    s.pieces[1].inside = "inFront".into();
    assert_eq!(
        planned(&s),
        Err(SketchProblem::Twin {
            at: at(SketchList::Pieces, 1),
            first: at(SketchList::Pieces, 0),
        })
    );
    // A centre without the mirror.
    let mut s = sketch_of("gonna");
    s.centres.push(mou_core::sketch::SketchCentre {
        piece: "back".into(),
        side: SketchSide::Back,
        kind: mou_core::CentreKind::Seam,
    });
    assert_eq!(
        planned(&s),
        Err(SketchProblem::EdgeOff {
            at: at(SketchList::Centres, 0)
        })
    );
    // A hem down to the knee: a drop; down to a level above the line: refused.
    let mut s = sketch_of("gonna");
    s.hems[0].to = HemTo::Level {
        level: HemLevel::Knee,
    };
    let plan = planned(&s).expect("planned");
    let drop = plan
        .edits
        .iter()
        .find_map(|e| match e {
            Edit::SetCurveDrop { mm, .. } => Some(*mm),
            _ => None,
        })
        .expect("a drop");
    assert!(
        (200.0..600.0).contains(&drop),
        "the knee {drop} mm below the hips"
    );
    let mut floor = s.clone();
    floor.hems[0].to = HemTo::Level {
        level: HemLevel::Floor,
    };
    let floor = planned(&floor).expect("planned");
    assert!(
        floor
            .edits
            .iter()
            .any(|e| matches!(e, Edit::SetCurveDrop { mm, .. } if *mm > drop + 300.0))
    );
}

/// A skirt whose front is cut twice and whose back once, its front piece named by a point
/// near the side seam: the wheel asked is what the garment turns (each piece counted for the
/// pieces of fabric it is cut as, not the stretches of the hem).
#[test]
fn a_wheel_on_pieces_cut_a_different_number_of_times() {
    for wheel in [Wheel::Quarter, Wheel::Full] {
        let mut sketch = sketch_of("gonna");
        sketch.pieces[1].mirrored = false;
        sketch.hems[0].wheel = Some(wheel);
        for point in &mut sketch.points {
            if point.id == "inFront"
                && let PointAt::Toward { along, .. } = &mut point.at
            {
                *along = Along::Fraction { t: 0.9 };
            }
        }
        let (engine, _) = drawn(&sketch);
        let view = engine.scene().pattern.view();
        let asked = match wheel {
            Wheel::Quarter => 90.0,
            _ => 360.0,
        };
        let mut hems = 0;
        for edge in view.pieces.iter().flat_map(|p| &p.edges).filter(|e| e.hem) {
            hems += 1;
            assert!(
                (edge.wheel_deg - asked).abs() <= WHEEL_TOL_DEG,
                "{wheel:?}: the skirt turns {:.3}°",
                edge.wheel_deg
            );
        }
        assert_eq!(hems, 2, "a hem on the front and one on the back");
    }
}

/// The plan of the largest sketch comes in slices (review M6-a-1 M5): a first one, one per
/// hem with a wheel, then the edits; the plan is the one made all at once.
#[test]
fn the_plan_of_the_flounced_skirt_comes_in_slices() {
    let sketch = make_sketches::flounced_skirt();
    assert_eq!(
        (sketch.points.len(), sketch.lines.len(), sketch.pieces.len()),
        (40, 11, 8)
    );
    assert!(sketch.hems.iter().all(|h| h.wheel.is_some()));
    let mut engine = engine_at_golden_size();
    let whole = engine.plan_sketch(&sketch).expect("planned");
    let mut job = engine.plan_sketch_start(&sketch).expect("begun");
    let mut slices = 1;
    let plan = loop {
        slices += 1;
        if let Some(done) = engine.plan_sketch_step(&sketch, &mut job) {
            break done.expect("planned");
        }
    };
    assert_eq!(plan, whole);
    // The points; the lines; the darts; the overlaps; the pieces; the hems in slices of
    // `HEM_SLICE_TAUT` taut lines, the edits with the last: six at least.
    assert!(slices >= 6, "{slices} slices");
    assert!(slices < 1 + sketch.hems.len() * 2 + 4, "{slices} slices");
}

/// Review M6-a-2 m13: the plan of the sketches with the most work for one slice comes in
/// slices, and gives what it gives whole: the band of 16 columns with a wheel on the waist
/// and the ring, planned; its 24 soft lines, `overlaps` once every line is drawn.
#[test]
fn the_plan_of_the_band_comes_in_slices() {
    for soft in [false, true] {
        let sketch = make_sketches::banded_skirt(soft);
        let mut engine = engine_at_golden_size();
        let whole = engine.plan_sketch(&sketch);
        if soft {
            assert_eq!(
                whole,
                Err(SketchProblem::Overlaps {
                    at: at(SketchList::Lines, 1),
                    with: Some(at(SketchList::Lines, 0)),
                })
            );
        } else {
            assert_eq!(whole.as_ref().map(|p| p.pieces.len()), Ok(7));
        }
        let mut job = engine.plan_sketch_start(&sketch).expect("begun");
        let done = loop {
            if let Some(done) = engine.plan_sketch_step(&sketch, &mut job) {
                break done;
            }
        };
        assert_eq!(done, whole);
    }
}

/// Review M6-a-2 m12: `trace` between two points of a ring takes the shorter way, as `onLine`:
/// without the mirror, the waist from the front to the right side is a quarter, not three.
#[test]
fn a_trace_on_a_ring_takes_the_shorter_way() {
    let edits = |from: LandmarkKey, to: LandmarkKey| {
        let point = |id: &str, key| mou_core::sketch::SketchPoint {
            id: id.into(),
            at: PointAt::Landmark { key },
        };
        let s = Sketch {
            symmetric: false,
            ease_mm: 0,
            points: vec![point("a", from), point("b", to)],
            lines: vec![SketchLine::Trace {
                id: "waist".into(),
                line: RefLineKey::Waist,
                from: Some("a".into()),
                to: Some("b".into()),
            }],
            darts: Vec::new(),
            pieces: Vec::new(),
            hems: Vec::new(),
            centres: Vec::new(),
        };
        planned(&s).expect("planned").edits.len()
    };
    let left = edits(LandmarkKey::WaistFront, LandmarkKey::WaistSideL);
    let right = edits(LandmarkKey::WaistFront, LandmarkKey::WaistSideR);
    let back = edits(LandmarkKey::WaistSideR, LandmarkKey::WaistFront);
    let half = edits(LandmarkKey::WaistFront, LandmarkKey::WaistBack);
    assert!(
        right < half,
        "a quarter: {right} edits, half the waist {half}"
    );
    assert!(left.abs_diff(right) <= 2, "left {left}, right {right}");
    assert!(back.abs_diff(right) <= 2, "back {back}, right {right}");
}
