//! The dress of the M3 (M3-T41, `tests/golden/abito/`): the bodice of `corpetto-piega` with
//! its four darts and no sleeves, and the half circle skirt of `gonna-ruota` below it, the two
//! sharing the line of the waist and its nodes; the front on the fold, the centre back a seam
//! on the bodice and on the skirt, an ease of 5 mm.
//!
//! What holds, and is pinned: the waist sewn as long on the bodice as on the skirt along each
//! of its stretches within 1 mm (the darts of the bodice split its front and its back in two;
//! expected under 0.01 mm), the side seams of the bodice and of the skirt on the same node of
//! the waist, the skirt at the fan of the half circle within 0.1°, nothing refused, nothing
//! flipped, the dress printed on A4 and on A0, at the sizes 38, 44 and 54; and the same fan
//! opened with the waist divided by the darts at the nine sizes (the probe of T41: whether
//! `spread` takes the fan when the front of the waist is made of two edges).

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use make_golden::{
    CHECK_SIZES, DRESS_BODICE, DRESS_SKIRT, GOLDEN_SIZE, Wheel, apply_size, build_dress,
    engine_at_golden_size, wheel_hem,
};
use mou_core::{
    Command, CurveId, Engine, FlattenIssueKind, NodeId, Paper, PatternView, PieceId, SeamKind,
};

/// The two sides of a stretch of the waist as sewn, mm.
const WAIST_MM: f64 = 1.0;
/// Every seam of the dress as sewn, mm.
const SEAM_MM: f64 = 1.0;
/// Each piece of the skirt against the fan asked, degrees (D59).
const FAN_DEG: f64 = 0.1;
/// The sizes of the probe: all nine.
const ALL_SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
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

/// The line of the waist: the one with a node on the centre front and on the centre back that
/// both the bodice and the skirt run along.
fn waist(engine: &Engine) -> CurveId {
    let view = engine.scene().pattern.view();
    let curves_of = |name: &str| -> Vec<CurveId> {
        let id = piece_named(engine, name);
        view.pieces
            .iter()
            .find(|p| p.id == id)
            .expect("on the table")
            .edges
            .iter()
            .map(|e| e.curve)
            .collect()
    };
    let bodice = curves_of(DRESS_BODICE[0]);
    let skirt = curves_of(DRESS_SKIRT[0]);
    let mut shared: Vec<CurveId> = bodice
        .into_iter()
        .filter(|c| skirt.contains(c) && !c.is_centre())
        .collect();
    shared.sort_unstable_by_key(|c| c.0);
    shared.dedup();
    assert_eq!(shared.len(), 1, "one line between bodice and skirt");
    shared[0]
}

/// What one size of the dress measures.
#[derive(Debug)]
struct Measured {
    /// Fan of the skirt front and back (`turnDeg`), degrees.
    turn_deg: [f64; 2],
    /// The turn of the skirt along its hem (`wheelDeg`), degrees.
    wheel_deg: f64,
    /// Ratio derived for the hem of the skirt front and back.
    spread: [f64; 2],
    /// Printed length of the hem of the skirt front and back, mm.
    hem_mm: [f64; 2],
    /// The stretches of the waist as sewn, each `[side 0, side 1]`, mm, in the order of the
    /// seams.
    waist_mm: Vec<[f64; 2]>,
    /// The pieces of each stretch of the waist, side 0 and side 1.
    waist_of: Vec<[String; 2]>,
    /// Worst difference of the seams as sewn, mm.
    worst_seam_mm: f64,
    /// How much the fabric pulls on each piece (bodice front, back, skirt front, back), %.
    tight_pct: [f32; 4],
    /// The notes of the pieces (`snug`, `loose`): allowed.
    notes: Vec<String>,
    /// The warnings and refusals of the pieces, and what stops the print.
    refused: Vec<String>,
    /// Sheets on A4 and A0.
    sheets: [usize; 2],
}

fn measure(engine: &mut Engine, print: bool) -> Measured {
    let hem = wheel_hem(engine);
    let waist = waist(engine);
    let view: PatternView = engine.scene().pattern.view().clone();
    let names = [
        DRESS_BODICE[0],
        DRESS_BODICE[1],
        DRESS_SKIRT[0],
        DRESS_SKIRT[1],
    ];
    let ids = names.map(|n| piece_named(engine, n));
    let mut m = Measured {
        turn_deg: [f64::NAN; 2],
        wheel_deg: f64::NAN,
        spread: [f64::NAN; 2],
        hem_mm: [0.0; 2],
        waist_mm: Vec::new(),
        waist_of: Vec::new(),
        worst_seam_mm: 0.0,
        tight_pct: [0.0; 4],
        notes: Vec::new(),
        refused: Vec::new(),
        sheets: [0; 2],
    };
    for (k, (&id, name)) in ids.iter().zip(names).enumerate() {
        let piece = view
            .pieces
            .iter()
            .find(|p| p.id == id)
            .expect("on the table");
        m.tight_pct[k] = piece.tight_pct;
        if let Some(r) = piece.refused {
            m.refused.push(format!("{name}: {r:?}"));
        }
        match piece.issue {
            None => {}
            Some(i @ (FlattenIssueKind::Snug | FlattenIssueKind::Loose)) => {
                m.notes.push(format!("{name}: {i:?}"));
            }
            Some(i) => m.refused.push(format!("{name}: {i:?}")),
        }
        if k >= 2 {
            for e in piece.edges.iter().filter(|e| e.curve == hem) {
                m.turn_deg[k - 2] = e.turn_deg;
                m.wheel_deg = e.wheel_deg;
                m.spread[k - 2] = e.spread;
                m.hem_mm[k - 2] += e.len_mm;
            }
        }
    }
    let edge_curve = |s: mou_core::SeamSideView| {
        view.pieces
            .iter()
            .find(|p| p.id == s.piece)
            .map(|p| p.edges[s.edge as usize].curve)
    };
    for seam in &view.seams {
        m.worst_seam_mm = m
            .worst_seam_mm
            .max((seam.sewn_mm[1] - seam.sewn_mm[0]).abs());
        if seam.kind == SeamKind::Join && seam.sides.iter().all(|&s| edge_curve(s) == Some(waist)) {
            m.waist_mm.push(seam.sewn_mm);
            m.waist_of.push(seam.sides.map(|s| {
                let k = ids.iter().position(|&id| id == s.piece).expect("a piece");
                names[k].to_owned()
            }));
        }
    }
    if print {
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
            if let Some(why) = pages.blocked {
                m.refused.push(format!("{paper:?}: {why:?}"));
            }
            m.sheets[k] = pages.sheets.len();
        }
        engine.submit(Command::PreviewPrint {
            paper: None,
            sizes: Box::default(),
        });
        settle(engine);
    }
    m
}

fn dress_at(size: u32) -> Engine {
    let mut engine = engine_at_golden_size();
    build_dress(&mut engine);
    if size != GOLDEN_SIZE {
        apply_size(&mut engine, size, 200);
    }
    settle(&mut engine);
    engine
}

fn check(what: &str, m: &Measured) {
    assert!(m.refused.is_empty(), "{what}: {:?}", m.refused);
    for (k, &fan) in m.turn_deg.iter().enumerate() {
        assert!(
            (fan - Wheel::Half.fan_deg()).abs() <= FAN_DEG,
            "{what}: skirt piece {k} at {fan:.3}°"
        );
        assert!(
            m.spread[k] > 1.0,
            "{what}: skirt piece {k} ×{}",
            m.spread[k]
        );
    }
    assert!(
        (m.wheel_deg - Wheel::Half.wheel_deg()).abs() <= make_golden::WHEEL_FABRIC_PIECES * FAN_DEG,
        "{what}: the skirt at {}°",
        m.wheel_deg
    );
    assert_eq!(m.waist_mm.len(), 4, "{what}: the waist {:?}", m.waist_mm);
    for w in &m.waist_mm {
        assert!(
            (w[1] - w[0]).abs() <= WAIST_MM,
            "{what}: waist {:?}",
            m.waist_mm
        );
    }
    assert!(m.worst_seam_mm < SEAM_MM, "{what}: {} mm", m.worst_seam_mm);
}

/// The probe of T41 at the nine sizes: the fan of the hem with the waist divided by the
/// mouths of the darts of the bodice.
#[test]
fn the_skirt_of_the_dress_opens_with_the_waist_divided_by_the_darts() {
    let mut engine = dress_at(GOLDEN_SIZE);
    for (k, size) in ALL_SIZES.into_iter().enumerate() {
        apply_size(&mut engine, size, 300 + u32::try_from(k).unwrap());
        settle(&mut engine);
        let what = format!("dress {size}");
        let m = measure(&mut engine, false);
        println!(
            "{what}: fan {:.3?}°, skirt {:.2}°, ratio {:.3?}, waist {:.4?} mm, worst seam {:.4} mm, tight {:.1?}%, {:?} {:?}",
            m.turn_deg,
            m.wheel_deg,
            m.spread,
            m.waist_mm,
            m.worst_seam_mm,
            m.tight_pct,
            m.notes,
            m.refused
        );
        check(&what, &m);
    }
}

/// The criteria of T41 at 38, 44 and 54, down to the print on A4 and A0.
#[test]
fn the_dress_sews_and_prints_at_the_three_sizes() {
    for size in CHECK_SIZES {
        let mut engine = dress_at(size);
        let what = format!("dress {size}");
        let m = measure(&mut engine, true);
        println!("{what}: {m:#?}");
        check(&what, &m);
        assert!(m.sheets.iter().all(|&s| s > 0), "{what}: {:?}", m.sheets);
    }
}

/// The side seams of the bodice and of the skirt meet the waist at the same node, and the
/// waist is one line of the document.
#[test]
fn bodice_and_skirt_share_the_node_of_the_side_at_the_waist() {
    let engine = dress_at(GOLDEN_SIZE);
    let waist = waist(&engine);
    let lines = &engine.document().lines;
    let waist_nodes = lines.curve(waist).expect("the waist").nodes.to_vec();
    // The lines that leave the waist at an inner node going down and going up: the side seams
    // (and the darts of the bodice). The node shared by a line above and one below is the side.
    let inner = &waist_nodes[1..waist_nodes.len() - 1];
    let shared: Vec<NodeId> = inner
        .iter()
        .copied()
        .filter(|&n| {
            lines
                .curves()
                .filter(|c| c.id != waist && (c.nodes[0] == n || c.nodes[c.nodes.len() - 1] == n))
                .count()
                == 2
        })
        .collect();
    assert_eq!(shared.len(), 1, "one node with a line above and one below");
}
