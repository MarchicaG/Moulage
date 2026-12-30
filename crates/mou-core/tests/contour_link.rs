//! Every point of the printed outline that the hem and the opening did not add is a point of
//! the piece on the body, carried rigidly (open note of M4: `FlatPiece::uv` is before the hem
//! and the opening, and no test tied the two).
//!
//! The chain, for a point `q` of an outline: `rim_at[q]` is a step of the rim, `mesh.rim[step]`
//! a vertex of the piece, `flat.uv[v]` where the flattening put it, `mesh.points[v]` where it
//! is on the body. Checked in two stages, on the reference garments that are lengthened or
//! opened, at the sizes the goldens check:
//!
//! 1. **Outline and flattening.** The outline before the hem (`PatternScene::outline`) is `uv`
//!    with y down, turned so that the grain follows the centre (D50) and moved to its box:
//!    every point is its vertex under one rotation and translation, to [`LINK_MM`] (welded
//!    lips move by `WELD_MM / 2`). Each of its edges is as long as on
//!    the body to [`BODY_STRAIN`].
//! 2. **Printed outline and flattening.** On the outline as printed
//!    (`PatternScene::opened`), an **anchor** is a point off the lengthened and opened edges
//!    whose rim step was a point of the outline before and is no neighbour's. A run of
//!    anchors that follow each other is its vertices under one rotation and translation, to
//!    [`LINK_MM`] (the opening turns the parts between its slits rigidly). Between two anchors
//!    with nothing lengthened or opened between them, the printed polyline is as long as the
//!    outline before between the same steps, to [`LINK_MM`]: a hinge only turns the two halves
//!    of the segment it is on.
//!
//! **Not expected to map**, and left out:
//! - the edges along a line that is lengthened or opened: the hem is moved down by the drop
//!   (its points keep the rim steps of the old hem, not their places) and an opened edge is
//!   redrawn through new points (`mou_pattern::spread`, "the edge afterwards");
//! - the point that continues an edge below the old hem: it has the rim step of the end it
//!   continues, so two neighbours with the same step are both left out;
//! - the hinges of the opening, added on segments of the stretch across: their step is
//!   between those of the ends of their segment. It may be **equal** to one of them (seen on
//!   `gonna-ruota`, waist: a hinge 1.06 mm from the point of step 91 has step 91 too), so a
//!   step does not always name one point: such a pair is no anchor, and only the lengths
//!   check it.

#![allow(clippy::cast_precision_loss)]

use std::collections::{HashMap, HashSet};

use glam::DVec2;
use mou_core::{Command, Engine, GestureId, Mode, PieceId};
use proptest::prelude::*;

/// A point is its flattened point, moved rigidly with the part it is on, to this, mm; and a
/// polyline between two anchors keeps its length to this. Welds move a point by
/// `WELD_MM / 2` = 0.0025 mm; the rest is rounding of the rotations the opening composes.
const LINK_MM: f64 = 0.005;

/// An edge of the outline is as long on the table as on the body to this fraction. The
/// flattening keeps the rim to about one percent (`FlatPiece::arc_len`); the outline draws
/// chords of the rim (Douglas-Peucker), the body is measured on the chords of its rim steps.
/// Measured at most 0.0003 on the reference garments.
const BODY_STRAIN: f64 = 0.002;

/// An edge shorter than this on the body is too short to say anything of its length, mm.
const BODY_MIN_MM: f64 = 20.0;

/// The reference garments with a drop or an opening.
const GARMENTS: [&str; 5] = [
    "gonna",
    "gonna-ruota",
    "abito",
    "gonna-guidata",
    "corpetto-manica",
];
const SIZES: [u32; 3] = [38, 44, 54];

fn golden(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn load(json: String, size: u32) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine
}

/// The lines the document lengthens or opens: their edges are not expected to map.
fn changed_curves(json: &str) -> HashSet<u32> {
    let doc: serde_json::Value = serde_json::from_str(json).expect("json");
    let mut out = HashSet::new();
    for key in ["drops", "fans", "spreads"] {
        for item in doc["edges"][key].as_array().into_iter().flatten() {
            let curve = item["curve"].as_u64().expect("a curve");
            out.insert(u32::try_from(curve).expect("a curve id"));
        }
    }
    out
}

/// The largest distance left between `to` and `from` moved onto it by the best rotation and
/// translation in the least squares: 2D Procrustes (Kabsch with a proper rotation), whose
/// angle is `atan2(Σ a×b, Σ a·b)` of the points about their centroids.
fn rigid_residual(from: &[DVec2], to: &[DVec2]) -> f64 {
    let n = from.len() as f64;
    let ca = from.iter().sum::<DVec2>() / n;
    let cb = to.iter().sum::<DVec2>() / n;
    let (mut cross, mut dot) = (0.0, 0.0);
    for (a, b) in from.iter().zip(to) {
        let (a, b) = (*a - ca, *b - cb);
        cross += a.perp_dot(b);
        dot += a.dot(b);
    }
    let rot = DVec2::from_angle(cross.atan2(dot));
    from.iter()
        .zip(to)
        .map(|(a, b)| (rot.rotate(*a - ca) + cb).distance(*b))
        .fold(0.0, f64::max)
}

/// Length of the polyline `points[from..=to]`, cyclic on a closed ring of `ring` points.
fn ring_length(points: &[DVec2], ring: usize, from: usize, to: usize) -> f64 {
    let steps = (to + ring - from) % ring;
    (0..steps)
        .map(|k| points[(from + k) % ring].distance(points[(from + k + 1) % ring]))
        .sum()
}

#[derive(Default)]
struct Tally {
    points: usize,
    anchors: usize,
    gaps: usize,
    worst_mm: f64,
    worst_strain: f64,
}

/// Checks one piece; adds to `tally`.
#[allow(clippy::too_many_lines)]
fn check_piece(
    engine: &Engine,
    id: PieceId,
    changed: &HashSet<u32>,
    what: &str,
    tally: &mut Tally,
) {
    let pattern = &engine.scene().pattern;
    let (Some(mesh), Some(flat), Some(before), Some(after)) = (
        pattern.mesh(id),
        pattern.flat(id),
        pattern.outline(id),
        pattern.opened(id),
    ) else {
        panic!("{what}: piece {id:?} not on the table");
    };
    let surface = engine.scene().body.surface();
    let rim = mesh.rim.len();
    let flat_at = |step: u32| {
        let uv = flat.uv[mesh.rim[step as usize % rim] as usize];
        DVec2::new(uv.x, -uv.y)
    };
    let body_at = |step: usize| {
        mesh.points[mesh.rim[step % rim] as usize].position_f64(surface.topo, surface.pos)
    };

    // 1. The outline before the hem: one rotation and translation of the flattening.
    let ring_b = before.points.len() - 1;
    let flattened: Vec<DVec2> = before.rim_at[..ring_b]
        .iter()
        .map(|&s| flat_at(s))
        .collect();
    let off = rigid_residual(&flattened, &before.points[..ring_b]);
    tally.worst_mm = tally.worst_mm.max(off);
    assert!(
        off <= LINK_MM,
        "{what}: piece {id:?}: the outline is {off} mm off the flattening moved rigidly"
    );
    for edge in &before.edges {
        let (from, to) = (edge.line.start as usize, edge.line.end as usize - 1);
        let table = ring_length(&before.points, ring_b, from, to);
        let (a, b) = (before.rim_at[from] as usize, before.rim_at[to] as usize);
        let body: f64 = (a..b).map(|s| body_at(s).distance(body_at(s + 1))).sum();
        if body >= BODY_MIN_MM {
            let strain = (table / body - 1.0).abs();
            tally.worst_strain = tally.worst_strain.max(strain);
            assert!(
                strain <= BODY_STRAIN,
                "{what}: piece {id:?}, edge on curve {}: {table} mm on the table, {body} on the body",
                edge.curve
            );
        }
    }

    // 2. The outline as printed.
    let ring = after.points.len() - 1;
    let index_b: HashMap<u32, usize> = before.rim_at[..ring_b]
        .iter()
        .enumerate()
        .map(|(q, &s)| (s, q))
        .collect();
    let mut on_changed = vec![false; ring];
    for edge in after.edges.iter().filter(|e| changed.contains(&e.curve)) {
        for q in edge.line.clone() {
            on_changed[q as usize % ring] = true;
        }
    }
    let step = |q: usize| after.rim_at[q % ring];
    let anchor: Vec<bool> = (0..ring)
        .map(|q| {
            !on_changed[q]
                && index_b.contains_key(&step(q))
                && step(q) != step(q + 1)
                && step(q) != step(q + ring - 1)
        })
        .collect();
    let anchors: Vec<usize> = (0..ring).filter(|&q| anchor[q]).collect();
    assert!(
        anchors.len() >= 2,
        "{what}: piece {id:?} has {} anchors",
        anchors.len()
    );
    tally.points += ring;
    tally.anchors += anchors.len();
    // Runs of anchors that follow each other, rigid on the flattening.
    // A piece with nothing lengthened or opened is one run: the walk then ends past the end.
    let start = (0..ring).find(|&q| !anchor[q]).unwrap_or(ring - 1);
    let mut run: Vec<usize> = Vec::new();
    for k in 1..=ring + 1 {
        let q = (start + k) % ring;
        if anchor[q] && k <= ring && run.first() != Some(&q) {
            run.push(q);
            continue;
        }
        if run.len() >= 2 {
            let printed: Vec<DVec2> = run.iter().map(|&q| after.points[q]).collect();
            let flattened: Vec<DVec2> = run.iter().map(|&q| flat_at(step(q))).collect();
            let off = rigid_residual(&flattened, &printed);
            tally.worst_mm = tally.worst_mm.max(off);
            assert!(
                off <= LINK_MM,
                "{what}: piece {id:?}, points {run:?}: {off} mm off the flattening moved rigidly"
            );
        }
        run.clear();
    }
    // Between two anchors with nothing lengthened or opened between: the same length.
    for (k, &a) in anchors.iter().enumerate() {
        let b = anchors[(k + 1) % anchors.len()];
        let between = (b + ring - a) % ring;
        if between == 0 || (0..=between).any(|j| on_changed[(a + j) % ring]) {
            continue;
        }
        let printed = ring_length(&after.points, ring, a, b);
        let was = ring_length(&before.points, ring_b, index_b[&step(a)], index_b[&step(b)]);
        let off = (printed - was).abs();
        tally.worst_mm = tally.worst_mm.max(off);
        tally.gaps += 1;
        assert!(
            off <= LINK_MM,
            "{what}: piece {id:?}, points {a}..{b}: {printed} mm printed, {was} before"
        );
    }
}

#[test]
fn the_printed_outline_is_the_body_where_nothing_is_added() {
    for name in GARMENTS {
        let json = golden(name);
        for size in SIZES {
            let what = format!("{name} {size}");
            let tally = check_garment(&json, size, &what);
            println!(
                "{what}: {} anchors of {} points, {} lengths between, worst {:.1e} mm, \
                 strain {:.4}",
                tally.anchors, tally.points, tally.gaps, tally.worst_mm, tally.worst_strain
            );
        }
    }
}

/// Checks every piece of `json` at `size`; what was found.
fn check_garment(json: &str, size: u32, what: &str) -> Tally {
    let changed = changed_curves(json);
    let engine = load(json.to_owned(), size);
    let mut tally = Tally::default();
    let ids: Vec<_> = engine.scene().pattern.seam_pieces().collect();
    assert!(!ids.is_empty(), "{what}: no pieces");
    for id in ids {
        check_piece(&engine, id, &changed, what, &mut tally);
    }
    tally
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    /// The circle skirt at any drop and fan: the same link, whatever the hem and the
    /// opening add (a fan the piece refuses leaves it lengthened only, which maps too).
    #[test]
    fn any_drop_and_fan_keeps_the_link(
        mm in 50.0..700.0_f64,
        deg in 5.0..85.0_f64,
        size in prop::sample::select(SIZES.to_vec()),
    ) {
        let mut doc: serde_json::Value =
            serde_json::from_str(&golden("gonna-ruota")).expect("json");
        doc["edges"]["drops"][0]["mm"] = mm.into();
        doc["edges"]["fans"][0]["deg"] = deg.into();
        check_garment(&doc.to_string(), size, &format!("gonna-ruota {size} +{mm} {deg}°"));
    }
}
