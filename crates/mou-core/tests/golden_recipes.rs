//! The reference garments of `tests/golden/` (M2-T09): the files are what the recipes of
//! `examples/make_golden.rs` write, byte for byte; every curve is a valid path at the sizes
//! 38, 44 and 54 and keeps to the reference line it was drawn on; the darts have their
//! lengths; the skirt has the hem of the physical test.

// Settings of the document are compared exactly: they are written, not computed.
#![allow(clippy::float_cmp)]

#[path = "common/last_digits.rs"]
mod last_digits;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use std::fmt::Write as _;

use glam::Vec3A;
use make_golden::{
    BUST_CLEARANCE_MM, CHECK_SIZES, GOLDEN_SIZE, Garment, SHOULDER_DART_MM, SKIRT_BACK_DARTS,
    SKIRT_FRONT_DARTS, SKIRT_HEM_ALLOWANCE_MM, SKIRT_HEM_DROP_MM, apply_size, build, document_json,
    engine_at_golden_size, golden_dir, replay, replay_edges,
};
use mou_core::{CurveId, Document, Engine, LandmarkKey, RefLineKey};

fn read(garment: Garment) -> (String, Document) {
    let path = golden_dir().join(garment.dir()).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let doc = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    (text, doc)
}

/// What each curve of a garment is, in document order: the reference line it follows, if
/// any, and its name in the messages.
fn curves_of(garment: Garment) -> &'static [(&'static str, Option<RefLineKey>)] {
    use RefLineKey as R;
    match garment {
        Garment::Skirt => &[
            ("waist", Some(R::Waist)),
            ("hip line", Some(R::Hips)),
            ("centre front", Some(R::CenterFront)),
            ("centre back", Some(R::CenterBack)),
            ("side seam", Some(R::SideL)),
            ("back dart", None),
        ],
        Garment::Bodice => &[
            ("neckline", Some(R::NeckBase)),
            ("shoulder seam", Some(R::ShoulderLineL)),
            ("armhole", Some(R::ArmholeL)),
            ("side seam", Some(R::SideL)),
            ("waist", Some(R::Waist)),
            ("centre front", Some(R::CenterFront)),
            ("centre back", Some(R::CenterBack)),
            ("front waist dart", None),
            ("side dart", None),
            ("back waist dart", None),
            ("shoulder dart", None),
        ],
    }
}

/// The file in the repository is what the recipe writes now: same bytes.
#[test]
fn the_files_are_what_the_recipes_write() {
    for garment in Garment::ALL {
        let (text, doc) = read(garment);
        let mut engine = engine_at_golden_size();
        build(&mut engine, garment);
        assert_eq!(*engine.document(), doc, "{garment:?}: same document");
        assert!(
            document_json(engine.document()) == text,
            "{garment:?}: tests/golden/{}/project.json differs from the recipe; \
             run `cargo run -p mou-core --release --example make_golden`",
            garment.dir()
        );
    }
}

/// The garments traced for the mirror (M3-T20) are what their recipe writes, and say what the
/// recipe says: the mirror on, no line along the centres, the front on the fold, the back open
/// for the bodice and sewn for the skirt, the hem and its margin of the skirt as in the half.
#[test]
fn the_files_traced_for_the_mirror_are_what_the_recipe_writes() {
    use make_golden::{Folded, build_folded};
    use mou_core::{CentreKind, EdgeKey};
    for garment in Folded::ALL {
        let path = golden_dir().join(garment.dir()).join("project.json");
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut engine = engine_at_golden_size();
        build_folded(&mut engine, garment);
        assert!(
            document_json(engine.document()) == text,
            "{garment:?}: tests/golden/{}/project.json differs from the recipe; \
             run `cargo run -p mou-core --release --example make_golden`",
            garment.dir()
        );
        let (_, half) = read(garment.half());
        let doc = engine.document();
        assert!(doc.symmetry, "{garment:?}: the mirror is on");
        assert_eq!(
            doc.lines.curves().count(),
            half.lines.curves().count() - 2,
            "{garment:?}: the half garment without its two lines along the centres"
        );
        assert_eq!(doc.pieces.len(), 2, "{garment:?}");
        let back = doc
            .pieces
            .iter()
            .find(|p| p.name == "Dietro")
            .expect("a back")
            .id;
        let front = doc
            .pieces
            .iter()
            .find(|p| p.name == "Davanti")
            .expect("a front")
            .id;
        let kind = |piece, curve| doc.edges.centre(EdgeKey { piece, curve });
        assert_eq!(
            kind(front, CurveId::CENTRE_FRONT),
            None,
            "{garment:?}: on the fold"
        );
        assert_eq!(
            kind(back, CurveId::CENTRE_BACK),
            Some(garment.centre_back()),
            "{garment:?}"
        );
        assert_eq!(
            garment.centre_back(),
            match garment {
                Folded::Skirt => CentreKind::Seam,
                Folded::Bodice => CentreKind::Open,
            }
        );
        // Margins and hem as in the half garment.
        assert_eq!(
            doc.edges.allowances().collect::<Vec<_>>(),
            half.edges.allowances().collect::<Vec<_>>(),
            "{garment:?}: margins"
        );
        assert_eq!(
            doc.edges.drops().collect::<Vec<_>>(),
            half.edges.drops().collect::<Vec<_>>(),
            "{garment:?}: hem"
        );
    }
}

/// Distance from `p` to a polyline, mm.
fn distance_to(points: &[Vec3A], closed: bool, point: Vec3A) -> f32 {
    let count = points.len();
    let segments = if closed { count } else { count - 1 };
    (0..segments)
        .map(|i| {
            let (start, end) = (points[i], points[(i + 1) % count]);
            let along = end - start;
            let t = ((point - start).dot(along) / along.length_squared().max(f32::MIN_POSITIVE))
                .clamp(0.0, 1.0);
            point.distance(start + along * t)
        })
        .fold(f32::INFINITY, f32::min)
}

/// Largest distance of a curve from the reference line it was drawn on, mm. The worst is
/// the bodice side seam at size 54, 8 mm in the crease under the arm: there the reference
/// line is the path of the base body carried to the bigger one, while the seam is recomputed
/// between its nodes. Everywhere else it is under 4 mm.
const OFF_REFERENCE_MM: f32 = 10.0;

/// How far from the bust point a front dart of the bodice stops, straight, mm, at any
/// size: 15 mm along the form at the size of the document.
const BUST_GAP_MM: [f32; 2] = [12.0, 18.5];
/// By how much the last 20 mm of a front dart may aim off the bust point, degrees.
const BUST_AIM_DEG: f32 = 15.0;
/// How far from the middle of the shoulder seam its dart may start at another size, mm.
const SHOULDER_DART_OFF_MM: f32 = 6.0;

/// A turn this large between consecutive segments of a curve is a fold back.
const FOLD_DEG: f32 = 135.0;

/// Largest turn between consecutive segments of a polyline, degrees: 180 is a fold back.
fn largest_turn_deg(points: &[Vec3A], closed: bool) -> f32 {
    let len = points.len();
    let count = if closed { len } else { len - 2 };
    (0..count)
        .map(|i| {
            let [first, middle, last] = [i, i + 1, i + 2].map(|k| points[k % len]);
            let incoming = (middle - first).normalize_or_zero();
            let outgoing = (last - middle).normalize_or_zero();
            incoming.dot(outgoing).clamp(-1.0, 1.0).acos().to_degrees()
        })
        .fold(0.0, f32::max)
}

/// Length of the curve between its nodes `from` and `to` (positions in its node list), mm.
fn span_mm(engine: &Engine, id: CurveId, from: usize, to: usize) -> f32 {
    let curve = engine.scene().curves.get(id).expect("derived");
    let index = &curve.path().node_index;
    let points = curve.polyline().points;
    let (a, b) = (index[from] as usize, index[to] as usize);
    points[a..=b].windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The skirt is the garment of the physical test: its hem (the hip line, `hem`) lengthened
/// and with the margin of a hem, on both pieces, as settings of the document.
fn skirt_has_its_hem(doc: &Document, hem: CurveId) {
    assert_eq!(doc.edges.drop(hem), SKIRT_HEM_DROP_MM);
    assert_eq!(doc.edges.drops().count(), 1);
    assert_eq!(doc.edges.allowances().count(), 2);
    for piece in doc.pieces.iter() {
        let edge = mou_core::EdgeKey {
            piece: piece.id,
            curve: hem,
        };
        assert_eq!(doc.edges.allowance(edge), SKIRT_HEM_ALLOWANCE_MM);
    }
}

/// Every curve is a valid surface path at every size, keeps within a few mm of the
/// reference line it was drawn on, and nowhere folds back; the darts keep their lengths.
#[test]
fn every_curve_is_valid_at_every_size() {
    for garment in Garment::ALL {
        let (_, doc) = read(garment);
        let mut engine = Engine::new();
        replay(&mut engine, &doc);
        assert!(engine.document().edges.is_empty(), "{garment:?}: as traced");
        replay_edges(&mut engine, &doc);
        assert_eq!(*engine.document(), doc, "{garment:?}: replayed");
        let ids = doc.lines.curve_ids().to_vec();
        let kinds = curves_of(garment);
        assert_eq!(ids.len(), kinds.len(), "{garment:?}: curves");
        assert_eq!(doc.pieces.len(), 2, "{garment:?}: pieces");
        let names: Vec<&str> = doc.pieces.iter().map(|p| p.name).collect();
        assert_eq!(names, ["Davanti", "Dietro"]);

        for (k, &size) in CHECK_SIZES.iter().enumerate() {
            apply_size(&mut engine, size, 10 + u32::try_from(k).expect("three"));
            assert_eq!(engine.curves_pending(), 0);
            let body = &engine.scene().body;
            let surface = body.surface();
            for (&id, &(name, reference)) in ids.iter().zip(kinds) {
                let what = format!("{garment:?} size {size}, {name}");
                let curve = engine.scene().curves.get(id).expect("derived");
                assert!(curve.error().is_none(), "{what}: {:?}", curve.error());
                assert!(!curve.stale(), "{what}");
                curve
                    .path()
                    .path
                    .validate(surface.topo)
                    .unwrap_or_else(|e| panic!("{what}: invalid path: {e:?}"));
                let line = curve.polyline();
                let turn = largest_turn_deg(line.points, line.closed);
                // The centre front dips into the navel at size 54 and turns there by about
                // 90 degrees: a fold back turns by nearly 180.
                assert!(turn < FOLD_DEG, "{what}: folds back by {turn} degrees");
                if let Some(key) = reference {
                    let reference = body.ref_line(key);
                    let off = line
                        .points
                        .iter()
                        .map(|&p| distance_to(reference.points, reference.closed, p))
                        .fold(0.0, f32::max);
                    assert!(off < OFF_REFERENCE_MM, "{what}: {off} mm off {key:?}");
                }
            }
            report(&engine, garment, &ids, size);
            if garment == Garment::Bodice {
                // The front darts follow the bust as the body changes: their tips are
                // points of the body. Measured: they stop 13.4 to 17.0 mm from the bust
                // point (straight) and aim 2 to 9 degrees off it (the form is round).
                for (gap, off) in bust_gaps(&engine, &ids) {
                    let what = format!("size {size}: a front dart");
                    assert!(
                        gap > BUST_GAP_MM[0] && gap < BUST_GAP_MM[1],
                        "{what} stops {gap} mm from the bust point"
                    );
                    assert!(
                        off < BUST_AIM_DEG,
                        "{what} aims {off} degrees off the bust point"
                    );
                }
                // The shoulder dart starts in the middle of the seam at the size of the
                // document. Its node is a point of the body, like every node: at 38 the
                // seam is 14.7 mm shorter and the body takes 12.0 of them from the half
                // next to the arm (62.4 and 53.1 mm), at 54 it is 25.4 mm longer, 14.3 of
                // them there (76.2 and 79.4). Both pieces share the node, so the seam
                // closes all the same; the dart is at most 4.7 mm from the middle.
                let [to_dart, from_dart] = shoulder_stretches(&engine, &ids);
                let from_middle = 0.5 * (to_dart - from_dart).abs();
                let most = if size == GOLDEN_SIZE {
                    0.05
                } else {
                    SHOULDER_DART_OFF_MM
                };
                assert!(
                    from_middle < most,
                    "size {size}: the shoulder dart is {from_middle} mm from the middle"
                );
            }
        }

        // The darts at the size of the document: the last curves, one of the skirt and four
        // of the bodice.
        apply_size(&mut engine, GOLDEN_SIZE, 20);
        let length = |id| engine.scene().curves.get(id).expect("derived").length_mm();
        match garment {
            Garment::Skirt => {
                assert_eq!((SKIRT_FRONT_DARTS.len(), SKIRT_BACK_DARTS.len()), (0, 1));
                let dart = ids[ids.len() - 1];
                assert!((length(dart) - SKIRT_BACK_DARTS[0].mm).abs() < 0.5);
                skirt_has_its_hem(&doc, ids[1]);
            }
            Garment::Bodice => {
                let darts = &ids[ids.len() - 4..];
                let apex = engine.scene().body.landmark(LandmarkKey::BustApexL);
                for &dart in &darts[..2] {
                    let points = engine.scene().curves.get(dart).expect("derived");
                    let end = *points.polyline().points.last().expect("points");
                    let gap = f64::from(end.distance(apex));
                    assert!(
                        gap <= BUST_CLEARANCE_MM + 0.5 && gap > BUST_CLEARANCE_MM - 5.0,
                        "a front dart stops {gap} mm from the bust point"
                    );
                }
                assert!((length(darts[3]) - SHOULDER_DART_MM).abs() < 0.5);
            }
        }
    }
}

/// The two stretches of the shoulder seam of the bodice, mm: from the neck to the node
/// where the dart starts, and from there to the shoulder point.
fn shoulder_stretches(engine: &Engine, ids: &[CurveId]) -> [f32; 2] {
    let shoulder = ids[1];
    assert_eq!(node_count(engine, shoulder), 3);
    [
        span_mm(engine, shoulder, 0, 1),
        span_mm(engine, shoulder, 1, 2),
    ]
}

/// For the two front darts of the bodice, from the waist and from the side: how far from
/// the bust point the dart stops, mm (straight, not along the form), and by how many
/// degrees its last 20 mm aim off it.
fn bust_gaps(engine: &Engine, ids: &[CurveId]) -> [(f32, f32); 2] {
    let apex = engine.scene().body.landmark(LandmarkKey::BustApexL);
    [7, 8].map(|dart| {
        let curve = engine.scene().curves.get(ids[dart]).expect("derived");
        let points = curve.polyline().points;
        let tip = *points.last().expect("points");
        let before = points
            .iter()
            .rev()
            .find(|p| p.distance(tip) >= 20.0)
            .expect("a dart longer than 20 mm");
        let aim = (tip - *before).normalize();
        let off = aim.dot((apex - tip).normalize()).clamp(-1.0, 1.0).acos();
        (tip.distance(apex), off.to_degrees())
    })
}

fn node_count(engine: &Engine, id: CurveId) -> usize {
    engine
        .document()
        .lines
        .curve(id)
        .expect("a curve")
        .nodes
        .len()
}

/// Position in the node list of curve `a` of the node it shares with curve `b`.
fn shared_node(engine: &Engine, a: CurveId, b: CurveId) -> usize {
    let lines = &engine.document().lines;
    let other = lines.curve(b).expect("a curve").nodes;
    let nodes = lines.curve(a).expect("a curve").nodes;
    nodes
        .iter()
        .position(|n| other.contains(n))
        .expect("the curves share a node")
}

/// The main lengths, for the record (`--nocapture`).
fn report(engine: &Engine, garment: Garment, ids: &[CurveId], size: u32) {
    let length = |k: usize| {
        engine
            .scene()
            .curves
            .get(ids[k])
            .expect("derived")
            .length_mm()
    };
    let (waist, side_seam, darts): (_, _, &[usize]) = match garment {
        Garment::Skirt => (0, 4, &[5]),
        Garment::Bodice => (4, 3, &[7, 8, 9, 10]),
    };
    let last = |k: usize| node_count(engine, ids[k]) - 1;
    let corner = shared_node(engine, ids[waist], ids[side_seam]);
    let waist_front = span_mm(engine, ids[waist], 0, corner);
    let waist_back = span_mm(engine, ids[waist], corner, last(waist));
    let mut line =
        format!("{garment:?} {size}: waist front {waist_front:.1} back {waist_back:.1}, darts");
    for &dart in darts {
        write!(line, " {:.1}", length(dart)).expect("a string");
    }
    match garment {
        Garment::Skirt => {
            let corner = shared_node(engine, ids[1], ids[side_seam]);
            let hips_front = span_mm(engine, ids[1], 0, corner);
            let hips_back = span_mm(engine, ids[1], corner, last(1));
            write!(
                line,
                ", hips front {hips_front:.1} back {hips_back:.1}, CF {:.1}, CB {:.1}, side {:.1}",
                length(2),
                length(3),
                length(4)
            )
            .expect("a string");
        }
        Garment::Bodice => {
            write!(
                line,
                ", neckline {:.1}, shoulder {:.1}, armhole {:.1}, side {:.1}, CF {:.1}, CB {:.1}",
                length(0),
                length(1),
                length(2),
                length(3),
                length(5),
                length(6)
            )
            .expect("a string");
            let [to_dart, from_dart] = shoulder_stretches(engine, ids);
            let [(waist_gap, waist_off), (side_gap, side_off)] = bust_gaps(engine, ids);
            write!(
                line,
                ", shoulder to the dart {to_dart:.1} and on {from_dart:.1}, front darts stop \
                 {waist_gap:.1} and {side_gap:.1} from the bust point, {waist_off:.0} and \
                 {side_off:.0} degrees off it"
            )
            .expect("a string");
        }
    }
    eprintln!("{line}");
}

/// No curve is defective for the cut (D31) at any size: none touches, crosses or folds
/// onto itself (`SurfacePath::check_simple`), none runs along another, none is
/// unsplittable (the overlay of all the curves of the garment).
#[test]
fn no_curve_is_defective_at_any_size() {
    use mou_mesh::cut::{CutCurve, CutWorkspace, Overlay, overlay};
    let mut ws = CutWorkspace::new();
    let mut out = Overlay::new();
    for garment in Garment::ALL {
        let (_, doc) = read(garment);
        let mut engine = Engine::new();
        replay(&mut engine, &doc);
        for (k, &size) in CHECK_SIZES.iter().enumerate() {
            apply_size(&mut engine, size, 10 + u32::try_from(k).expect("three"));
            let topo = engine.scene().body.topology();
            let curves = &engine.scene().curves;
            let mut cut = Vec::new();
            for &id in doc.lines.curve_ids() {
                let path = &curves.get(id).expect("derived").path().path;
                path.check_simple(topo, &mut ws)
                    .unwrap_or_else(|d| panic!("{garment:?} size {size}, curve {}: {d:?}", id.0));
                cut.push(CutCurve { key: id.0, path });
            }
            overlay(topo, &cut, &mut ws, &mut out);
            assert!(
                out.defects().is_empty(),
                "{garment:?} size {size}: {:?}",
                out.defects()
            );
        }
    }
}

/// The circle skirt of `tests/golden/gonna-ruota/` (M3-T27, D59) is what its recipe writes,
/// and says what the recipe says: the mirror on, half a circle as the fan of its hem line (45°
/// for each of its four half pieces of fabric), no ratio, the hem lengthened by 500 mm, the
/// back sewn at the centre.
#[test]
fn the_circle_skirt_is_what_the_recipe_writes() {
    use make_golden::{
        WHEEL_GOLDEN, WHEEL_GOLDEN_DIR, WHEEL_HEM_DROP_MM, Wheel, build_wheel, wheel_hem,
    };
    use mou_core::{CentreKind, EdgeKey};
    let path = golden_dir().join(WHEEL_GOLDEN_DIR).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = engine_at_golden_size();
    build_wheel(&mut engine, WHEEL_GOLDEN);
    assert!(
        document_json(engine.document()) == text,
        "tests/golden/{WHEEL_GOLDEN_DIR}/project.json differs from the recipe; \
         run `cargo run -p mou-core --release --example make_golden`"
    );
    assert_eq!(WHEEL_GOLDEN, Wheel::Half);
    let doc = engine.document();
    assert!(doc.symmetry, "the mirror is on");
    let hem = wheel_hem(&engine);
    let edges = &doc.edges;
    assert_eq!(edges.fans().collect::<Vec<_>>(), [(hem, 45.0)]);
    assert_eq!(edges.spreads().count(), 0, "no ratio");
    assert_eq!(edges.drop(hem), WHEEL_HEM_DROP_MM);
    let back = doc
        .pieces
        .iter()
        .find(|p| p.name == "Dietro")
        .expect("a back")
        .id;
    let centre = edges.centre(EdgeKey {
        piece: back,
        curve: CurveId::CENTRE_BACK,
    });
    assert_eq!(centre, Some(CentreKind::Seam));
}

/// The trousers of `tests/golden/pantaloni-patta/` (M8) are what the recipe writes: those of
/// `pantaloni` with a fly of 16 cm at the centre front and the waistband, and nothing else.
#[test]
fn the_trousers_with_a_fly_are_what_the_recipe_writes() {
    use make_golden::{FLY_BAND_MM, FLY_GOLDEN_DIR, build_fly_trousers};
    use mou_core::{Closure, ClosureFrom, ClosureKind, Edit};
    let path = golden_dir().join(FLY_GOLDEN_DIR).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = build_fly_trousers();
    assert!(document_json(engine.document()) == text, "not the recipe");
    let edges = &engine.document().edges;
    let fly = Closure {
        from: ClosureFrom::Start,
        mm: Some(160.0),
        kind: ClosureKind::Fly,
    };
    assert_eq!(edges.closures().get(CurveId::CENTRE_FRONT), Some(fly));
    assert_eq!(edges.closures().iter().count(), 1);
    assert_eq!(edges.bands().get(CurveId(0)), Some(FLY_BAND_MM));
    for edit in [
        Edit::SetClosure {
            curve: CurveId::CENTRE_FRONT,
            closure: None,
        },
        Edit::SetBand {
            curve: CurveId(0),
            mm: None,
        },
    ] {
        let gesture = None;
        engine.submit(mou_core::Command::Edit { edit, gesture });
    }
    engine.process();
    let plain = golden_dir().join("pantaloni/project.json");
    let plain = std::fs::read_to_string(plain).expect("the trousers");
    assert!(document_json(engine.document()) == plain, "something else");
}

/// The skirt and the trousers with an elastic (M11) are what the recipe writes: the garment under each
/// with its elastic, and nothing else.
#[test]
fn the_garments_pulled_on_are_what_the_recipe_writes() {
    use make_golden::{PULLED_ON, PULLED_ON_MM, build_pulled_on};
    for (dir, base) in PULLED_ON {
        let read = |dir: &str| {
            let path = golden_dir().join(dir).join("project.json");
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        };
        let mut engine = build_pulled_on(base);
        assert!(
            document_json(engine.document()) == read(dir),
            "{dir}: not the recipe"
        );
        let own: Vec<_> = engine.document().edges.bands().elastics().collect();
        assert_eq!(own, [(CurveId(0), PULLED_ON_MM)], "{dir}");
        let (curve, mm, gesture) = (CurveId(0), None, mou_core::GestureId(2));
        engine.submit(mou_core::Command::SetElastic { curve, mm, gesture });
        engine.process();
        assert!(
            document_json(engine.document()) == read(base),
            "{dir}: something else"
        );
    }
}

/// The skirt and the dress with a flounce (M8) are what the recipe writes: the garment under each
/// with its flounce, and nothing else.
#[test]
fn the_garments_with_a_flounce_are_what_the_recipe_writes() {
    use make_golden::{FLOUNCED, build_flounced};
    use mou_core::Flounce;
    for (dir, base, curve, spec) in FLOUNCED {
        let read = |dir: &str| {
            let path = golden_dir().join(dir).join("project.json");
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        };
        let mut engine = build_flounced(base, curve, spec);
        assert!(
            document_json(engine.document()) == read(dir),
            "{dir}: not the recipe"
        );
        let own = engine.document().edges.flounces().one();
        assert_eq!(own, Some(Flounce { on: curve, spec }), "{dir}");
        let (flounce, gesture) = (None, mou_core::GestureId(2));
        engine.submit(mou_core::Command::SetFlounce {
            curve,
            flounce,
            gesture,
        });
        engine.process();
        assert!(
            document_json(engine.document()) == read(base),
            "{dir}: something else"
        );
    }
}

/// The bodice with a puffed sleeve of `tests/golden/corpetto-manica/` (M3-T35) and the same
/// bodice with the sleeve as traced beside it (the example "Corpetto con manica") are what
/// their recipe writes, and say what it says: the mirror on, an ease of 10 mm, the crown
/// opened by 1.4 and not gathered on purpose (the seam gathers it), the hem gathered and
/// opened by 1.6, no hem lengthened; the traced one the same with no opening.
#[test]
fn the_bodice_with_a_sleeve_is_what_the_recipe_writes() {
    use make_golden::{
        SLEEVE_CROWN_RATIO, SLEEVE_EASE_MM, SLEEVE_GOLDEN_DIR, SLEEVE_HEM_RATIO,
        SLEEVE_TRACED_FILE, build_sleeve,
    };
    use mou_core::EdgeKey;
    for (puffed, file) in [(false, SLEEVE_TRACED_FILE), (true, "project.json")] {
        let path = golden_dir().join(SLEEVE_GOLDEN_DIR).join(file);
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let s = build_sleeve(puffed);
        let apart = last_digits::differs(&document_json(s.engine.document()), &text);
        assert_eq!(
            apart, None,
            "tests/golden/{SLEEVE_GOLDEN_DIR}/{file} differs from the recipe; \
             run `cargo run -p mou-core --release --example make_golden`"
        );
        let doc = s.engine.document();
        assert!(doc.symmetry, "the mirror is on");
        assert_eq!(doc.fit.ease_mm, SLEEVE_EASE_MM);
        assert_eq!(doc.edges.drops().count(), 0, "no hem lengthened");
        let edges = &doc.edges;
        let crown = EdgeKey {
            piece: s.piece,
            curve: s.armhole,
        };
        let hem = EdgeKey {
            piece: s.piece,
            curve: s.ring,
        };
        if puffed {
            let mut spreads: Vec<_> = edges.spreads().collect();
            spreads.sort_by_key(|(edge, _)| edge.curve.0);
            assert_eq!(
                spreads,
                [(crown, SLEEVE_CROWN_RATIO), (hem, SLEEVE_HEM_RATIO)]
            );
            assert_eq!(edges.gathered_edges(), [hem]);
        } else {
            assert_eq!(edges.spreads().count(), 0, "no opening");
            assert!(edges.gathered_edges().is_empty(), "no gather");
        }
    }
}

/// The dress of `tests/golden/abito/` (M3-T41) is what its recipe writes, and says what it
/// says: the mirror on, an ease of 5 mm, the hem of the skirt lengthened by 500 mm and opened
/// to half a circle (45° a piece), no ratio, the back of the bodice and of the skirt sewn at
/// the centre.
#[test]
fn the_dress_is_what_the_recipe_writes() {
    use make_golden::{
        DRESS_BODICE, DRESS_EASE_MM, DRESS_GOLDEN_DIR, DRESS_SKIRT, WHEEL_HEM_DROP_MM, build_dress,
        wheel_hem,
    };
    use mou_core::{CentreKind, EdgeKey};
    let path = golden_dir().join(DRESS_GOLDEN_DIR).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = engine_at_golden_size();
    build_dress(&mut engine);
    assert!(
        document_json(engine.document()) == text,
        "tests/golden/{DRESS_GOLDEN_DIR}/project.json differs from the recipe; \
         run `cargo run -p mou-core --release --example make_golden`"
    );
    let doc = engine.document();
    assert!(doc.symmetry, "the mirror is on");
    assert_eq!(doc.fit.ease_mm, DRESS_EASE_MM);
    let hem = wheel_hem(&engine);
    let edges = &doc.edges;
    assert_eq!(edges.fans().collect::<Vec<_>>(), [(hem, 45.0)]);
    assert_eq!(edges.spreads().count(), 0, "no ratio");
    assert_eq!(edges.drop(hem), WHEEL_HEM_DROP_MM);
    for name in [DRESS_BODICE[1], DRESS_SKIRT[1]] {
        let back = doc
            .pieces
            .iter()
            .find(|p| p.name == name)
            .expect("a back")
            .id;
        let centre = edges.centre(EdgeKey {
            piece: back,
            curve: CurveId::CENTRE_BACK,
        });
        assert_eq!(centre, Some(CentreKind::Seam), "{name}");
    }
}
