//! The circle skirt (M3-T27, D56, D59): the skirt traced on the body for the mirror, without
//! darts, its hem line 40 mm below the waist, lengthened by 500 mm and opened to the fan of its
//! line at which the garment is a whole circle (90° per half piece) or half a circle (45°, the
//! garment of the physical test and of `tests/golden/gonna-ruota/`), at the nine sizes.
//!
//! What holds, and is pinned (the criteria of D59): each piece at the fan asked within 0.1°
//! and the garment at its circle (`wheelDeg`), nothing refused, the side seam straight (under 3 mm of sagitta on the hip, the limit of D56:
//! with the line of the hem on the hip line it is not, so the recipe traces it 40 mm below the
//! waist), its two sides as long as each other as sewn within 0.01 mm, the garment printed on
//! A4 and on A0. The whole circle at 54 was expected too large for one sheet of A0 (`tooLarge`,
//! D59, from the turn of T27): with the fan counted from the centre to the side its ratios are
//! smaller and it fits; the test pins that.
//!
//! The ratio derived for a fan is not held to the 6 of the ratios of the document (M3 review
//! C, M1): for a fan it grows with the length of the skirt. The whole circle is pinned with the
//! hem lengthened by 300 to 1000 mm at the nine sizes, and three quarters of a circle at 38 by
//! 1000 mm: none refused.

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use glam::DVec2;
use make_golden::{
    CHECK_SIZES, GOLDEN_SIZE, Wheel, apply_size, build_wheel, build_wheel_with,
    engine_at_golden_size, wheel_hem,
};
use mou_core::{
    Command, Edit, EditLabel, Engine, FlattenIssueKind, NotPrintable, Paper, PatternEdgeKind,
    PatternView, PieceId,
};

/// The limit of D56 on the hip of the side seam, mm.
const SIDE_SAGITTA_MM: f64 = 3.0;
/// The side seam is measured for its sagitta down to this far from the waist, mm: the hip.
const HIP_MM: f64 = 200.0;
/// The two sides of a seam as sewn, mm.
const SEAM_MM: f64 = 1.0;
/// The two sides of the side seam as sewn, mm (D59).
const SIDE_MM: f64 = 0.01;
/// Each piece against the fan asked, degrees (D59).
const FAN_DEG: f64 = 0.1;
/// The sizes of the criteria of D59: all nine.
const ALL_SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

/// The circle skirt `wheel` with the line of its hem `line_mm` below the waist (or on the hip
/// line) at `size`, in the pattern mode, settled.
fn wheel_at(wheel: Wheel, line_mm: Option<f64>, size: u32) -> Engine {
    let mut engine = engine_at_golden_size();
    if line_mm == make_golden::WHEEL_LINE_MM {
        build_wheel(&mut engine, wheel);
    } else {
        build_wheel_with(&mut engine, wheel, line_mm);
    }
    if size != GOLDEN_SIZE {
        apply_size(&mut engine, size, 200);
    }
    settle(&mut engine);
    engine
}

fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
}

/// Distance of `p` from the line through `a` and `b`.
fn off_line(a: DVec2, b: DVec2, p: DVec2) -> f64 {
    let d = b - a;
    (d.perp_dot(p - a) / d.length().max(1e-12)).abs()
}

/// The sagitta of `points` against their chord, mm, over the whole polyline and over its
/// first `head_mm` along it.
fn sagitta(points: &[DVec2], head_mm: f64) -> (f64, f64) {
    let (a, b) = (points[0], points[points.len() - 1]);
    let whole = points
        .iter()
        .map(|&p| off_line(a, b, p))
        .fold(0.0, f64::max);
    let mut along = 0.0;
    let mut end = points.len() - 1;
    for (k, w) in points.windows(2).enumerate() {
        along += w[0].distance(w[1]);
        if along >= head_mm {
            end = k + 1;
            break;
        }
    }
    let head = &points[..=end];
    let (a, b) = (head[0], head[head.len() - 1]);
    let top = head.iter().map(|&p| off_line(a, b, p)).fold(0.0, f64::max);
    (whole, top)
}

/// What one size of a circle skirt measures.
#[derive(Debug)]
struct Measured {
    /// Fan of the front and of the back as the table says it (`turnDeg`), degrees.
    turn_deg: [f64; 2],
    /// The turn of the garment along the hem (`wheelDeg`), degrees.
    wheel_deg: f64,
    /// Ratio of the hem of the front and of the back.
    spread: [f64; 2],
    /// Sagitta of the side seam, whole and on the hip, front and back, mm.
    side_sagitta_mm: [(f64, f64); 2],
    /// Length of the side seam on the front and on the back as sewn, mm.
    side_mm: [f64; 2],
    /// Worst difference of the seams as sewn, mm.
    worst_seam_mm: f64,
    /// Printed length of the hem of the front and of the back, mm.
    hem_mm: [f64; 2],
    /// Angle between the side and the centre at the hem, front and back, degrees: what the
    /// piece covers of the circle (a quarter of a whole circle is 90).
    fan_deg: [f64; 2],
    /// The box of the cut line of the front and of the back, mm.
    cut_box_mm: [[f64; 2]; 2],
    /// The notes of the pieces (`snug`, `loose`): allowed.
    notes: Vec<String>,
    /// The warnings and refusals of the pieces, and what stops the print on A4.
    refused: Vec<String>,
    /// What stops the print on A0.
    a0_blocked: Option<NotPrintable>,
    sheets: [usize; 2],
}

fn piece_named(engine: &Engine, name: &str) -> PieceId {
    engine
        .document()
        .pieces
        .iter()
        .find(|p| p.name == name)
        .expect("a piece")
        .id
}

/// The side seam `side` of `piece` (its outline `opened`) from the waist down, and the angle
/// between it and the centre at the hem along their last 100 mm, degrees.
fn side_and_fan(
    opened: &mou_pattern::outline::PatternPiece,
    piece: &mou_core::PatternPieceView,
    side: usize,
    hem: mou_core::CurveId,
) -> (Vec<DVec2>, f64) {
    let pts = |e: usize| -> Vec<DVec2> {
        let line = opened.edges[e].line.clone();
        opened.points[line.start as usize..line.end as usize].to_vec()
    };
    // Each line from the waist down: the end nearer the waist first.
    let waist = piece
        .edges
        .iter()
        .position(|e| e.kind == PatternEdgeKind::Free && e.curve != hem)
        .map(pts)
        .expect("the waist");
    let down = |mut line: Vec<DVec2>| {
        let near = |p: DVec2| {
            waist
                .iter()
                .map(|w| w.distance(p))
                .fold(f64::INFINITY, f64::min)
        };
        if near(line[0]) > near(line[line.len() - 1]) {
            line.reverse();
        }
        line
    };
    let side_pts = down(pts(side));
    let centre = piece
        .edges
        .iter()
        .position(|e| matches!(e.kind, PatternEdgeKind::Fold | PatternEdgeKind::CentreSeam))
        .expect("the centre");
    let centre_pts = down(pts(centre));
    let tail = |l: &[DVec2]| {
        let end = l[l.len() - 1];
        let from = l
            .iter()
            .rev()
            .find(|p| p.distance(end) > 100.0)
            .copied()
            .unwrap_or(l[0]);
        (end - from).normalize()
    };
    let fan = tail(&side_pts)
        .angle_to(tail(&centre_pts))
        .abs()
        .to_degrees();
    (side_pts, fan)
}

fn measure(engine: &mut Engine) -> Measured {
    let hem = wheel_hem(engine);
    let view: PatternView = engine.scene().pattern.view().clone();
    let pieces = [
        piece_named(engine, "Davanti"),
        piece_named(engine, "Dietro"),
    ];
    let mut m = Measured {
        turn_deg: [f64::NAN; 2],
        wheel_deg: f64::NAN,
        spread: [f64::NAN; 2],
        side_sagitta_mm: [(f64::NAN, f64::NAN); 2],
        side_mm: [f64::NAN; 2],
        worst_seam_mm: 0.0,
        hem_mm: [0.0; 2],
        fan_deg: [f64::NAN; 2],
        cut_box_mm: [[0.0; 2]; 2],
        notes: Vec::new(),
        refused: Vec::new(),
        a0_blocked: None,
        sheets: [0; 2],
    };
    for (k, &id) in pieces.iter().enumerate() {
        let piece = view
            .pieces
            .iter()
            .find(|p| p.id == id)
            .expect("on the table");
        if let Some(r) = piece.refused {
            m.refused.push(format!("{id:?}: {r:?}"));
        }
        match piece.issue {
            None => {}
            Some(i @ (FlattenIssueKind::Snug | FlattenIssueKind::Loose)) => {
                m.notes.push(format!("{id:?}: {i:?}"));
            }
            Some(i) => m.refused.push(format!("{id:?}: {i:?}")),
        }
        for e in piece.edges.iter().filter(|e| e.curve == hem) {
            m.turn_deg[k] = e.turn_deg;
            m.wheel_deg = e.wheel_deg;
            m.spread[k] = e.spread;
            m.hem_mm[k] += e.len_mm;
        }
        let opened = engine.scene().pattern.opened(id).expect("an outline");
        let side = piece
            .edges
            .iter()
            .position(|e| e.kind == PatternEdgeKind::Seam)
            .expect("the side seam");
        let (side_pts, fan) = side_and_fan(opened, piece, side, hem);
        m.fan_deg[k] = fan;
        let cut = engine.scene().pattern.cut_line(id).expect("a cut line");
        let extent = cut.bbox[1] - cut.bbox[0];
        m.cut_box_mm[k] = [extent.x, extent.y];
        m.side_sagitta_mm[k] = sagitta(&side_pts, HIP_MM);
        m.side_mm[k] = piece.edges[side].len_mm / piece.edges[side].spread;
    }
    for seam in &view.seams {
        let len = seam.sides.map(|s| {
            view.pieces
                .iter()
                .find(|p| p.id == s.piece)
                .map_or(f64::NAN, |p| {
                    let e = &p.edges[s.edge as usize];
                    e.len_mm / e.spread
                })
        });
        m.worst_seam_mm = m.worst_seam_mm.max((len[1] - len[0]).abs());
    }
    for (k, paper) in [Paper::A4, Paper::A0].into_iter().enumerate() {
        engine.submit(Command::PreviewPrint {
            paper: Some(paper),
            sizes: Box::default(),
        });
        settle(engine);
        let pages = engine
            .scene()
            .pattern
            .view()
            .pages
            .clone()
            .expect("a preview");
        match (pages.blocked, paper) {
            (None, _) => {}
            (Some(why), Paper::A4) => m.refused.push(format!("A4: {why:?}")),
            (Some(why), Paper::A0) => m.a0_blocked = Some(why),
        }
        m.sheets[k] = pages.sheets.len();
    }
    m
}

/// The numbers of the circle skirts at the three sizes, with the line of the hem on the hip
/// line and 40 mm below the waist: for the report and the guide of the physical test.
#[test]
#[ignore = "prints the measures of the circle skirts"]
fn print_the_measures_of_the_circle_skirts() {
    for line in [None, Some(40.0)] {
        for wheel in Wheel::ALL {
            for size in CHECK_SIZES {
                let mut engine = wheel_at(wheel, line, size);
                let m = measure(&mut engine);
                println!("{line:?} {wheel:?} {size}: {m:#?}");
            }
        }
    }
}

/// The criteria of D59 at the nine sizes: each piece at its fan within 0.1°, the garment at
/// its circle, nothing refused, the side straight and sewn within 0.01
/// mm, every seam under 1 mm, the garment on A4 and on A0 (the whole circle at 54 too).
#[test]
fn the_circle_skirts_open_and_sew_at_every_size() {
    for wheel in Wheel::ALL {
        let mut engine = wheel_at(wheel, make_golden::WHEEL_LINE_MM, GOLDEN_SIZE);
        for (k, size) in ALL_SIZES.into_iter().enumerate() {
            apply_size(&mut engine, size, 300 + u32::try_from(k).unwrap());
            settle(&mut engine);
            let what = format!("{wheel:?} {size}");
            let m = measure(&mut engine);
            println!(
                "{what}: fan {:.3?}°, garment {:.2}°, ratio {:.3?}, side {:.3?} mm, sagitta {:.2?}, worst seam {:.4} mm, A4 {} A0 {} {:?}",
                m.turn_deg,
                m.wheel_deg,
                m.spread,
                m.side_mm,
                m.side_sagitta_mm.map(|s| s.1),
                m.worst_seam_mm,
                m.sheets[0],
                m.sheets[1],
                m.a0_blocked
            );
            assert!(m.refused.is_empty(), "{what}: {:?}", m.refused);
            for (k, (&fan, &ratio)) in m.turn_deg.iter().zip(&m.spread).enumerate() {
                assert!(
                    (fan - wheel.fan_deg()).abs() <= FAN_DEG,
                    "{what}: piece {k} at {fan:.3}°"
                );
                assert!(ratio > 1.0, "{what}: piece {k} ×{ratio}");
            }
            assert!(
                (m.wheel_deg - wheel.wheel_deg()).abs()
                    <= make_golden::WHEEL_FABRIC_PIECES * FAN_DEG,
                "{what}: the garment at {}°",
                m.wheel_deg
            );
            for (k, (_, hip)) in m.side_sagitta_mm.iter().enumerate() {
                assert!(
                    *hip < SIDE_SAGITTA_MM,
                    "{what}: side {k}: {hip:.2} mm of sagitta on the hip"
                );
            }
            assert!(
                (m.side_mm[0] - m.side_mm[1]).abs() <= SIDE_MM,
                "{what}: side seam {:?}",
                m.side_mm
            );
            assert!(m.worst_seam_mm < SEAM_MM, "{what}: {} mm", m.worst_seam_mm);
            assert!(m.sheets[0] > 0, "{what}: {:?}", m.sheets);
            // Counted from the centre to the side (D59) a quarter of the whole circle at 54
            // is ×2.3 and ×3.6, no longer too large for a sheet of A0 as the turn of T27 was.
            let a0: Option<NotPrintable> = m.a0_blocked;
            assert_eq!(a0, None, "{what}: on A0");
        }
    }
}

/// The hem drops of the whole circle at the nine sizes (M3 review C, M1): at ×6 a whole
/// circle at 38 stopped at +500 mm.
const LONG_DROPS_MM: [f64; 4] = [300.0, 500.0, 700.0, 1000.0];

/// Sets the drop of the hem of the circle skirt of `engine` to `mm` and the fan of its line
/// to `deg`, and settles.
fn lengthen(engine: &mut Engine, mm: f64, deg: f64) {
    let hem = wheel_hem(engine);
    for (edit, label) in [
        (Edit::SetCurveDrop { curve: hem, mm }, EditLabel::SetHemDrop),
        (
            Edit::SetHemFan {
                curve: hem,
                deg: Some(deg),
            },
            EditLabel::SetSpread,
        ),
    ] {
        engine
            .apply_line_edit(edit, None, label)
            .unwrap_or_else(|reason| panic!("a valid edit: {reason:?}"));
    }
    settle(engine);
}

/// Each piece of the skirt of `engine` at `deg` within 0.1°, nothing refused (A0 aside: a
/// long whole circle is larger than a sheet), the side sewn within 0.01 mm; the largest ratio
/// derived.
fn check_long(engine: &mut Engine, what: &str, deg: f64) -> f64 {
    let m = measure(engine);
    println!(
        "{what}: fan {:.3?}°, garment {:.2}°, ratio {:.3?}, side {:.3?} mm, A4 {} A0 {:?}",
        m.turn_deg, m.wheel_deg, m.spread, m.side_mm, m.sheets[0], m.a0_blocked
    );
    assert!(m.refused.is_empty(), "{what}: {:?}", m.refused);
    for (k, &fan) in m.turn_deg.iter().enumerate() {
        assert!(
            (fan - deg).abs() <= FAN_DEG,
            "{what}: piece {k} at {fan:.3}°"
        );
    }
    assert!(
        (m.wheel_deg - deg * make_golden::WHEEL_FABRIC_PIECES).abs()
            <= make_golden::WHEEL_FABRIC_PIECES * FAN_DEG,
        "{what}: the garment at {}°",
        m.wheel_deg
    );
    assert!(
        (m.side_mm[0] - m.side_mm[1]).abs() <= SIDE_MM,
        "{what}: side seam {:?}",
        m.side_mm
    );
    m.spread[0].max(m.spread[1])
}

/// A whole circle with its hem lengthened by 300 to 1000 mm at the nine sizes, and three
/// quarters of a circle at 38 by 1000 mm: opened, at their fan, sewn (M3 review C, M1).
#[test]
fn long_circle_skirts_open_at_every_size() {
    let mut engine = wheel_at(Wheel::Full, make_golden::WHEEL_LINE_MM, GOLDEN_SIZE);
    let full = Wheel::Full.fan_deg();
    for (k, size) in ALL_SIZES.into_iter().enumerate() {
        apply_size(&mut engine, size, 400 + u32::try_from(k).unwrap());
        settle(&mut engine);
        let mut most = Vec::new();
        for mm in LONG_DROPS_MM {
            lengthen(&mut engine, mm, full);
            most.push(check_long(
                &mut engine,
                &format!("whole {size} +{mm}"),
                full,
            ));
        }
        println!("whole circle {size}: largest ratio by drop {most:.2?}");
    }
    apply_size(&mut engine, 38, 500);
    settle(&mut engine);
    let three = 0.75 * full;
    lengthen(&mut engine, 1000.0, three);
    let most = check_long(&mut engine, "three quarters 38 +1000", three);
    println!("three quarters 38 +1000: largest ratio {most:.2}");
}

/// With the line of the hem on the hip line the side keeps the curve of the hip: more than the
/// 3 mm of D56 on the back at 44, which is why the recipe moves the line up.
#[test]
fn on_the_hip_line_the_side_is_curved() {
    let mut engine = wheel_at(Wheel::Half, None, GOLDEN_SIZE);
    let m = measure(&mut engine);
    let hip = m.side_sagitta_mm.map(|(_, hip)| hip);
    assert!(hip.iter().any(|&h| h > SIDE_SAGITTA_MM), "{hip:?}");
}

/// Native against wasm32 for the circle skirts (as `scripts/wasm-parity.mjs` does for the
/// garments of `garments_pdf`): writes the documents and the native PDFs to
/// `target/wasm-parity-wheel/`, the steps of `print` in `scripts/wasm-parity/lib.rs`.
#[test]
#[ignore = "writes the native side of the parity of the circle skirts"]
fn wasm_parity_write_the_circle_skirts() {
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/wasm-parity-wheel");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a directory");
    for wheel in Wheel::ALL {
        let mut engine = engine_at_golden_size();
        build_wheel(&mut engine, wheel);
        let json = serde_json::to_string(engine.document()).expect("a document");
        for size in CHECK_SIZES {
            for (paper, name) in [(Paper::A4, "a4"), (Paper::A0, "a0")] {
                let mut engine = Engine::new();
                engine.submit(Command::LoadDocument { json: json.clone() });
                engine.process();
                engine.submit(Command::ApplySize {
                    size,
                    gesture: mou_core::GestureId(50),
                });
                engine.process();
                while engine.curves_pending() > 0 {
                    engine.update_graph();
                }
                engine.submit(Command::SetMode {
                    mode: mou_core::Mode::Pattern,
                });
                settle(&mut engine);
                engine.mark_all_dirty();
                engine.process();
                let _ = engine.write_update_json();
                engine.submit(Command::ExportPdf {
                    paper,
                    title: Some("Prova".into()),
                    sizes: Box::default(),
                });
                engine.process();
                let pdf = engine.take_export();
                let base = format!("w-{wheel:?}-{size}-{name}");
                std::fs::write(dir.join(format!("{base}.doc.json")), &json).expect("write");
                std::fs::write(dir.join(format!("{base}.native.pdf")), &pdf).expect("write");
            }
        }
    }
}
