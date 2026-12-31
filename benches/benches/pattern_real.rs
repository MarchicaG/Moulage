//! `pattern/flatten_bodice_front` (budget 20 ms; moved here from `mou-pattern` in M2-T18): the
//! whole flattening of the front of the reference bodice of `tests/golden/` at size 44, a piece
//! the job has not just seen: conformal map, rigid steps until they settle, rim made true,
//! checks, with the analysis of both matrices and buffers that have already grown. What the
//! engine runs for a piece whose triangles changed (a line dragged across it). `mou-pattern`
//! cannot replay the reference garments, which need `mou-core`; this crate can.
//!
//! `pattern/spread` (M3-T21, budget 0.5 ms): the front of the reference skirt traced for the
//! mirror (`tests/golden/gonna-piega`, on the fold), its hem lengthened to 500 mm, opened
//! along the hem to 1.6 times its length: the copy of the lengthened outline and the opening,
//! with buffers that have already grown. What the engine runs for each piece at every frame
//! of the drag of an opening, before the seams and the cutting line.
//!
//! `pattern/spread_to_fan` (D59, budget 1 ms): the same lengthened front opened along the hem
//! to a fan of 45 degrees from the fold, half a circle skirt: the copy of the outline, the
//! search for the ratio and the opening. What the engine runs for a piece whose flared hem
//! is not in the cache: at every frame of the drag of a fan, and when the size changes.

//!
//! `pattern/dart_proposal` (M3-T38, budget 150 ms): the whole search for a dart of the front
//! of the reference bodice **without its two darts**, at size 44, which pulls by 18%: the copy
//! of the piece, the choice of the candidates, each of them slit and flattened up to its
//! preview, the two best flattened again to where they settle, with buffers that have already
//! grown. What "Proponi una pince" runs, a few units per frame. The guard of the benchmark
//! also times the slices: no call of `advance` may take 8 ms, whatever it is asked.

//!
//! `pattern/facing` (M8, `docs/plans/M8-paramontura.md` T2, budget 0.1 ms): the facing of the
//! longest border of the reference bodice at size 44 that gets one, all its parts with their
//! outlines, with buffers that have already grown. What the scene runs for each faced border
//! when the pattern changes. With `MOU_FACING_SURVEY=38,44,54` the guard also prints, for
//! every closed border of every reference garment at those sizes, whether it gets a facing
//! and of what width: the survey of what holds on real garments.

//!
//! `pattern/collar` (M10, `docs/plans/M10-colletto.md` T2, budget 0.05 ms): the stand and the
//! fall of the reference blouse with buttons (`tests/golden/camicetta`) at size 44, with their
//! outlines, from the strip `waistband` cuts for its neckline with the lap at both ends. What
//! the scene runs for the collar when the pattern changes.

// The recipes of the reference garments, to replay the bodice (`lines` is a module of them).
#[path = "../../crates/mou-core/tests/common/lines.rs"]
mod lines;

#[allow(dead_code, unexpected_cfgs, clippy::duplicate_mod)]
#[path = "../../crates/mou-core/examples/make_golden.rs"]
mod make_golden;

// A reference garment on its table as the rings read it.
#[allow(dead_code)]
#[path = "../../crates/mou-core/tests/common/sim_garment.rs"]
mod sim_garment;

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use glam::DVec3;
use mou_core::{
    Command, CurveId, Document, Edit, EditLabel, Engine, GestureId, Mode, PatternEdgeKind,
    PatternEdgeView, UiUpdate,
};
use mou_pattern::allowance::{AllowanceWorkspace, Allowances, CutLine, Sewing, cut_line_with};
use mou_pattern::band::{BandInput, BandPiece, BandSpec, waistband};
use mou_pattern::collar::{CollarInput, CollarPart, CollarPiece, collar};
use mou_pattern::darts::{DartInput, DartProposer};
use mou_pattern::facing::{
    FACING_WIDTH_MM, FacingInput, FacingPiece, FacingSpec, FacingWorkspace, facing,
};
use mou_pattern::flatten::{FlatPiece, FlattenJob};
use mou_pattern::hem::copy_piece;
use mou_pattern::lap::{Lap, LapInput, LapWorkspace, front_facing, lap, lap_mm};
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, RimKind, extract};
use mou_pattern::pocket::{PocketError, PocketInput, PocketWorkspace, pocket_bag};
use mou_pattern::rings::{RingPiece, Rings, rings};
use mou_pattern::sheet::CentreSide;
use mou_pattern::spread::{FAN_TOL_DEG, Rigid, SpreadWorkspace, base_fan, spread, spread_to_fan};

/// How far the hem of the skirt of `pattern/spread` is lengthened, mm, and the ratio it is
/// opened by.
const SPREAD_HEM_DROP_MM: f64 = 500.0;
const SPREAD_RATIO: f64 = 1.6;

/// The fan the hem of the skirt of `pattern/spread_to_fan` is opened to, degrees.
const SPREAD_FAN_DEG: f64 = 45.0;

fn flatten_bodice_front(c: &mut Criterion) {
    // `make_golden::golden_dir` is relative to the manifest of `mou-core`.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/golden")
        .join(make_golden::Garment::Bodice.dir())
        .join("project.json");
    let text = std::fs::read_to_string(&path).expect("the golden bodice");
    let doc: Document = serde_json::from_str(&text).expect("a document");
    let mut engine = Engine::new();
    make_golden::replay(&mut engine, &doc);
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
    let scene = engine.scene();
    let body = &scene.body;
    let cut = scene.pieces.mesh().expect("the cut of the current lines");
    // The front: the piece whose seed is on the front of the body.
    let surface = body.surface();
    let front = doc
        .pieces
        .iter()
        .find(|p| {
            body.surface_point(p.seed)
                .expect("a seed on the body")
                .position(surface.topo, surface.pos)
                .z
                > 0.0
        })
        .expect("the front of the bodice");
    let region = scene.pieces.region(front.id).expect("the front is cut");
    let mut piece = PieceMesh::new();
    assert_eq!(
        extract(cut, region, &mut PieceWorkspace::new(), &mut piece),
        Ok(())
    );
    let mut pos: Vec<DVec3> = Vec::new();
    piece.positions(body.topology(), body.positions(), &mut pos);

    let mut job = FlattenJob::new();
    // Guard: the flattening is there, and it is of the whole piece.
    assert_eq!(job.start(&piece, &pos, None), Ok(()));
    assert!(job.advance(u32::MAX));
    assert_eq!(job.flat().uv.len(), pos.len());
    println!(
        "pattern/flatten_bodice_front: {} triangles, {:?}, issue {:?}",
        piece.topo.face_count(),
        job.stats(),
        job.flat().issue
    );
    let mut group = c.benchmark_group("pattern");
    group.bench_function("flatten_bodice_front", |b| {
        b.iter(|| {
            job.workspace().forget();
            let started = job.start(black_box(&piece), black_box(&pos), None);
            let done = job.advance(u32::MAX);
            black_box((started.is_ok(), done, job.flat().uv.len()))
        });
    });
    group.finish();
}

fn spread_skirt_front(c: &mut Criterion) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/golden/gonna-piega/project.json");
    let json = std::fs::read_to_string(&path).expect("the golden skirt traced for the mirror");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.process();
    // The hem of the document, lengthened to 500 mm.
    let (hem, _) = (engine.document().edges.drops().next()).expect("a lengthened hem");
    let gesture = GestureId(900);
    engine.submit(Command::Edit {
        edit: Edit::SetCurveDrop {
            curve: hem,
            mm: SPREAD_HEM_DROP_MM,
        },
        gesture: Some(gesture),
    });
    engine.submit(Command::EndGesture { gesture });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine.mark_all_dirty();
    engine.process();
    let update = engine.write_update_json().expect("an update").to_owned();
    let update: UiUpdate = serde_json::from_str(&update).expect("an update");
    let view = update.pattern.expect("the pattern section");
    // The front: the piece on the fold.
    let front = (view.pieces.iter())
        .find(|p| p.edges.iter().any(|e| e.kind == PatternEdgeKind::Fold))
        .expect("a piece on the fold");
    let centre: Vec<Option<CentreKind>> = (front.edges.iter())
        .map(|edge| match edge.kind {
            PatternEdgeKind::Fold => Some(CentreKind::Fold),
            PatternEdgeKind::CentreSeam => Some(CentreKind::Seam),
            PatternEdgeKind::CentreOpen => Some(CentreKind::Open),
            _ => None,
        })
        .collect();
    let pattern = &engine.scene().pattern;
    let long = pattern.hemmed(front.id).expect("on the table").clone();
    let rigid = Rigid {
        centre: &centre,
        legs: &[],
        rise: &[],
    };
    let mut ws = SpreadWorkspace::new();
    let mut opened = PatternPiece::new();
    // Guard: the hem is the one lengthened, and it opens with a slit every 5 mm.
    copy_piece(&long, &mut opened);
    let done = spread(&mut opened, hem.0, SPREAD_RATIO, rigid, &mut ws).expect("an opened hem");
    let hem_mm: f64 = (long.edges.iter())
        .filter(|edge| edge.curve == hem.0)
        .map(|edge| edge.len_mm)
        .sum();
    println!(
        "pattern/spread: {} points and a hem of {hem_mm:.0} mm, lengthened by {} mm; opened: \
         {} points, {done:?}",
        long.points.len(),
        engine.document().edges.drop(hem),
        opened.points.len(),
    );
    assert!((engine.document().edges.drop(hem) - SPREAD_HEM_DROP_MM).abs() < 1e-9);
    assert!(f64::from(done.slits) > 0.9 * hem_mm / 5.0, "{done:?}");
    assert!((done.added_mm - (SPREAD_RATIO - 1.0) * hem_mm).abs() < 1e-6);
    let mut group = c.benchmark_group("pattern");
    group.bench_function("spread", |b| {
        b.iter(|| {
            copy_piece(black_box(&long), &mut opened);
            let done = spread(&mut opened, hem.0, black_box(SPREAD_RATIO), rigid, &mut ws);
            black_box((done.is_ok(), opened.points.len()))
        });
    });
    // Guard: the fan is more than the piece has, and it is found.
    let base = base_fan(&long, hem.0, rigid, &mut ws).expect("a fan");
    copy_piece(&long, &mut opened);
    let (done, ratio) =
        spread_to_fan(&mut opened, hem.0, SPREAD_FAN_DEG, rigid, &mut ws).expect("a fan of 45");
    println!(
        "pattern/spread_to_fan: from {base:.3} degrees to {:.4} at {ratio:.4} in {} measures; \
         opened: {} points, {done:?}",
        done.fan_deg,
        ws.fan_steps(),
        opened.points.len(),
    );
    assert!(base < SPREAD_FAN_DEG - 10.0 && !done.is_none(), "{done:?}");
    assert!((done.fan_deg - SPREAD_FAN_DEG).abs() <= FAN_TOL_DEG);
    group.bench_function("spread_to_fan", |b| {
        b.iter(|| {
            copy_piece(black_box(&long), &mut opened);
            let done = spread_to_fan(
                &mut opened,
                hem.0,
                black_box(SPREAD_FAN_DEG),
                rigid,
                &mut ws,
            );
            black_box((done.is_ok(), opened.points.len()))
        });
    });
    group.finish();
}

/// The lines of the bodice, in the order the recipe draws them, that are the two darts of
/// its front (`crates/mou-core/tests/flatten_golden.rs`).
const FRONT_DARTS: [usize; 2] = [7, 8];

/// No call of `DartProposer::advance` may take this long, ms: the share of a frame the
/// plan gives to a proposal (`docs/plans/M3-e.md`, section 3).
const SLICE_MS: f64 = 8.0;

/// The front of the reference bodice without its two darts: its mesh, where its vertices
/// are, its pattern, and its rim arcs along the centre front.
fn front_without_darts() -> (PieceMesh, Vec<DVec3>, FlatPiece, Vec<u32>) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/golden")
        .join(make_golden::Garment::Bodice.dir())
        .join("project.json");
    let text = std::fs::read_to_string(&path).expect("the golden bodice");
    let doc: Document = serde_json::from_str(&text).expect("a document");
    let mut engine = Engine::new();
    make_golden::replay(&mut engine, &doc);
    for line in FRONT_DARTS {
        let id = doc.lines.curve_at(line).id;
        engine
            .apply_line_edit(Edit::RemoveCurve { id }, None, EditLabel::DeleteLine)
            .expect("a dart of the front");
    }
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
    let scene = engine.scene();
    let body = &scene.body;
    let cut = scene.pieces.mesh().expect("the cut of the current lines");
    let front = doc
        .pieces
        .iter()
        .find(|p| p.name == "Davanti")
        .expect("the front of the bodice");
    let region = scene.pieces.region(front.id).expect("the front is cut");
    let mut piece = PieceMesh::new();
    assert_eq!(
        extract(cut, region, &mut PieceWorkspace::new(), &mut piece),
        Ok(())
    );
    let mut pos: Vec<DVec3> = Vec::new();
    piece.positions(body.topology(), body.positions(), &mut pos);
    let mut job = FlattenJob::new();
    assert_eq!(job.start(&piece, &pos, None), Ok(()));
    assert!(job.advance(u32::MAX));
    let flat = job.flat().clone();
    // The centre front: the stretches on the plane of symmetry of the body.
    let centre: Vec<u32> = (0u32..)
        .zip(&piece.rim_arcs)
        .filter(|(i, arc)| {
            arc.kind != RimKind::Dart
                && piece
                    .arc_vertices(*i as usize)
                    .all(|v| pos[v as usize].x.abs() < 1.0)
        })
        .map(|(i, _)| i)
        .collect();
    (piece, pos, flat, centre)
}

fn dart_proposal(c: &mut Criterion) {
    let (piece, pos, flat, centre) = front_without_darts();
    // No dart from the centre front.
    let input = DartInput {
        mesh: &piece,
        pos: &pos,
        flat: &flat,
        straight: &[],
        barred: &centre,
        opened: false,
    };

    // Guard: the piece pulls, a dart is proposed, and no slice is long: the start, and every
    // call of `advance`, one unit at a time (the largest units alone) and a frame's worth.
    let mut proposer = DartProposer::new();
    assert_eq!(proposer.start(&input), Ok(()));
    assert!(proposer.advance(u32::MAX));
    let dart = *proposer.best().expect("a dart");
    assert!(
        flat.tight > 0.15 && dart.tight < 0.6 * flat.tight,
        "{dart:?}"
    );
    let mut worst = [0.0f64; 3];
    for (k, steps) in [(1, 1), (2, 64)] {
        let clock = std::time::Instant::now();
        assert_eq!(proposer.start(&input), Ok(()));
        worst[0] = worst[0].max(1e3 * clock.elapsed().as_secs_f64());
        loop {
            let clock = std::time::Instant::now();
            let done = proposer.advance(steps);
            worst[k] = worst[k].max(1e3 * clock.elapsed().as_secs_f64());
            if done {
                break;
            }
        }
        assert_eq!(proposer.best(), Some(&dart));
    }
    println!(
        "pattern/dart_proposal: {} triangles, {} candidates, from {:.2}% to {:.2}% with a mouth \
         of {:.1} mm; the longest slice: {:.2} ms to start, {:.2} ms one unit at a time, {:.2} ms \
         64 at a time",
        piece.topo.face_count(),
        proposer.candidates().len(),
        100.0 * flat.tight,
        100.0 * dart.tight,
        dart.mouth_mm,
        worst[0],
        worst[1],
        worst[2]
    );
    assert!(worst.iter().all(|&ms| ms < SLICE_MS), "{worst:?} ms");

    let mut group = c.benchmark_group("pattern");
    group.bench_function("dart_proposal", |b| {
        b.iter(|| {
            let started = proposer.start(black_box(&input));
            let done = proposer.advance(u32::MAX);
            black_box((started.is_ok(), done, proposer.best().is_some()))
        });
    });
    group.finish();
}

/// The reference garment `name` at `size`, and for each of its closed borders what
/// [`facing`] says, printed if `print`. Returns the engine and the longest border that
/// gets a facing.
fn faced(name: &str, size: u32, print: bool) -> (Engine, Option<usize>) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).expect("a reference garment");
    let engine = sim_garment::garment(&json, size);
    let pieces = sim_garment::Pieces::of(&engine);
    let mut best: Option<(usize, f64)> = None;
    {
        let table = engine.scene().pattern.seams();
        let sewn = pieces.sewn(&engine);
        let list: Vec<RingPiece<'_>> = sewn
            .iter()
            .map(|piece| RingPiece {
                outline: piece.outline,
                centre: piece.centre,
                gather: piece.gather,
                copy: piece.copy,
            })
            .collect();
        let mut found = Rings::new();
        rings(table, &list, &mut found);
        let (mut ws, mut out) = (FacingWorkspace::new(), FacingPiece::new());
        let spec = FacingSpec {
            width_mm: FACING_WIDTH_MM,
            open: &[],
        };
        for (ring, border) in found.closed() {
            let input = FacingInput {
                table,
                pieces: &list,
                rings: &found,
                ring,
            };
            let done = facing(&input, &spec, &mut ws, &mut out);
            if done.is_ok() && best.is_none_or(|(_, mm)| border.printed_mm > mm) {
                best = Some((ring, border.printed_mm));
            }
            if !print {
                continue;
            }
            // Where the border is on its pieces: 0 at the top of their boxes, 1 at the
            // bottom. A neckline is near 0, a hem near 1.
            let edges = found.edges_of(ring);
            let (mut height, mut count) = (0.0, 0.0);
            for e in edges {
                let outline = list[e.piece as usize].outline;
                for p in outline.edge_points(e.edge as usize) {
                    height += p.y / outline.bbox[1].y;
                    count += 1.0;
                }
            }
            let darts = out.dart_at_mm.len();
            let said = match done {
                Ok(()) => format!(
                    "{:.1} mm wide, {} parts, {darts} darts",
                    out.width_mm,
                    out.parts.len()
                ),
                Err(why) => format!("{why:?}"),
            };
            println!(
                "| {name} | {size} | {ring} | {:.0} | {} | {:.2} | {said} |",
                border.printed_mm,
                edges.len(),
                height / count
            );
        }
    }
    (engine, best.map(|(ring, _)| ring))
}

fn facing_bodice(c: &mut Criterion) {
    if let Ok(sizes) = std::env::var("MOU_FACING_SURVEY") {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/golden");
        let mut names: Vec<String> = std::fs::read_dir(&root)
            .expect("the reference garments")
            .map(|entry| entry.expect("an entry").path())
            .filter(|path| path.join("project.json").is_file())
            .map(|path| {
                path.file_name()
                    .expect("a name")
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        println!("| Garment | Size | Ring | Printed mm | Edges | Height | Facing |");
        println!("| --- | --- | --- | --- | --- | --- | --- |");
        for name in &names {
            for size in sizes.split(',').filter_map(|s| s.trim().parse().ok()) {
                faced(name, size, true);
            }
        }
    }
    let (engine, ring) = faced(make_golden::Garment::Bodice.dir(), 44, false);
    let ring = ring.expect("a border of the bodice gets a facing");
    let pieces = sim_garment::Pieces::of(&engine);
    let table = engine.scene().pattern.seams();
    let sewn = pieces.sewn(&engine);
    let list: Vec<RingPiece<'_>> = sewn
        .iter()
        .map(|piece| RingPiece {
            outline: piece.outline,
            centre: piece.centre,
            gather: piece.gather,
            copy: piece.copy,
        })
        .collect();
    let mut found = Rings::new();
    rings(table, &list, &mut found);
    let input = FacingInput {
        table,
        pieces: &list,
        rings: &found,
        ring,
    };
    let spec = FacingSpec {
        width_mm: FACING_WIDTH_MM,
        open: &[],
    };
    let (mut ws, mut out) = (FacingWorkspace::new(), FacingPiece::new());
    let mut piece = PatternPiece::new();
    // Guard: the facing is there, with a part that has an outline.
    assert_eq!(facing(&input, &spec, &mut ws, &mut out), Ok(()));
    out.outline(0, &mut piece);
    assert_eq!(piece.edges.len(), 4);
    println!(
        "pattern/facing: ring {ring}, {:.0} mm, {} parts, {} points in the first, {:.1} mm wide",
        found.rings[ring].printed_mm,
        out.parts.len(),
        piece.points.len(),
        out.width_mm
    );
    let mut group = c.benchmark_group("pattern");
    group.bench_function("facing", |b| {
        b.iter(|| {
            let done = facing(black_box(&input), black_box(&spec), &mut ws, &mut out);
            for part in 0..out.parts.len() {
                out.outline(part, &mut piece);
            }
            black_box((done.is_ok(), piece.points.len()))
        });
    });
    group.finish();
}

/// One line of the survey of [`pocket_bag_skirt`]: the stretch of the plan on every
/// edge of garment `name` at `size` that is a seam, long enough and falling.
fn pocket_survey(name: &str, size: u32) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).expect("a reference garment");
    let engine = sim_garment::garment(&json, size);
    let pieces = sim_garment::Pieces::of(&engine);
    let (mut ws, mut out) = (PocketWorkspace::new(), PatternPiece::new());
    let (mut seams, mut bags, mut shape, mut short) = (0, 0, 0, 0);
    let mut room = f64::INFINITY;
    for sew in &pieces.sewn(&engine) {
        for (edge, e) in sew.outline.edges.iter().enumerate() {
            let line = sew.outline.edge_points(edge);
            let fall = (line[line.len() - 1].y - line[0].y) / e.len_mm;
            if !matches!(e.kind, RimKind::Seam { .. }) || e.len_mm < 330.0 || fall.abs() < 0.8 {
                continue;
            }
            seams += 1;
            let input = PocketInput {
                outline: sew.outline,
                edge: u32::try_from(edge).expect("few edges"),
                span_mm: [70.0, 260.0],
                top_first: fall > 0.0,
            };
            match pocket_bag(&input, &mut ws, &mut out) {
                Ok(()) => {
                    bags += 1;
                    room = room.min(out.label_room_mm);
                }
                Err(PocketError::Shape) => shape += 1,
                Err(PocketError::Short) => short += 1,
            }
        }
    }
    println!("| {name} | {size} | {seams} | {bags} | {shape} | {short} | {room:.0} |");
}

/// The bag of a pocket in the side seam of the reference skirt at size 44
/// (`pattern/pocket_bag`): the stretch of the plan, 190 mm from 70 mm below the top of
/// the seam (`docs/plans/M8-tasche.md`, choice 3).
fn pocket_bag_skirt(c: &mut Criterion) {
    // `MOU_POCKET_SURVEY=38,44,54`: what every long seam that falls says, on the
    // garments that have a side seam.
    if let Ok(sizes) = std::env::var("MOU_POCKET_SURVEY") {
        println!("| Garment | Size | Seams | Bag | Shape | Short | Room mm |");
        println!("| --- | --- | --- | --- | --- | --- | --- |");
        for name in ["gonna", "gonna-guidata", "pantaloni", "abito", "tuta"] {
            for size in sizes.split(',').filter_map(|s| s.trim().parse().ok()) {
                pocket_survey(name, size);
            }
        }
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/golden")
        .join(make_golden::Garment::Skirt.dir())
        .join("project.json");
    let json = std::fs::read_to_string(&path).expect("the reference skirt");
    let engine = sim_garment::garment(&json, 44);
    let pieces = sim_garment::Pieces::of(&engine);
    let sewn = pieces.sewn(&engine);
    // The side seam: of the seams long enough for a pocket, the one that falls the most.
    let mut side: Option<(usize, u32, f64)> = None;
    for (piece, sew) in sewn.iter().enumerate() {
        for (edge, e) in sew.outline.edges.iter().enumerate() {
            let line = sew.outline.edge_points(edge);
            if !matches!(e.kind, RimKind::Seam { .. }) || e.len_mm < 330.0 {
                continue;
            }
            let fall = (line[line.len() - 1].y - line[0].y) / e.len_mm;
            if side.is_none_or(|(_, _, best)| fall.abs() > f64::abs(best)) {
                side = Some((piece, u32::try_from(edge).expect("few edges"), fall));
            }
        }
    }
    let (piece, edge, fall) = side.expect("a side seam");
    let input = PocketInput {
        outline: sewn[piece].outline,
        edge,
        span_mm: [70.0, 260.0],
        top_first: fall > 0.0,
    };
    let (mut ws, mut out) = (PocketWorkspace::new(), PatternPiece::new());
    // Guard: the bag is there.
    assert_eq!(pocket_bag(&input, &mut ws, &mut out), Ok(()));
    println!(
        "pattern/pocket_bag: piece {piece}, edge {edge}, fall {fall:.2}, {} points of {} on the seam, box {:.0} x {:.0} mm, room {:.0} mm",
        out.points.len(),
        out.edges[0].line.len(),
        out.size().x,
        out.size().y,
        out.label_room_mm
    );
    let mut group = c.benchmark_group("pattern");
    group.bench_function("pocket_bag", |b| {
        b.iter(|| {
            let done = pocket_bag(black_box(&input), &mut ws, &mut out);
            black_box((done.is_ok(), out.points.len()))
        });
    });
    group.finish();
}

/// The lap and the facing of the front of a piece of the reference bodice on the fold at size 44
/// (`pattern/lap`): the first piece with an edge on the centre that takes them, with the
/// cutting line it has with no margin on that edge and 10 mm on the others, and the lap of
/// a 12 mm button (`docs/plans/M8-bottoni.md`).
fn lap_bodice(c: &mut Criterion) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/golden")
        .join("corpetto-piega")
        .join("project.json");
    let json = std::fs::read_to_string(&path).expect("the reference bodice on the fold");
    let engine = sim_garment::garment(&json, 44);
    let pieces = sim_garment::Pieces::of(&engine);
    let sewn = pieces.sewn(&engine);
    let (mut ws, mut out, mut facing) = (LapWorkspace::new(), Lap::new(), PatternPiece::new());
    let (mut cut_ws, mut cut) = (AllowanceWorkspace::new(), CutLine::new());
    let mut found = None;
    for (piece, sew) in sewn.iter().enumerate() {
        for (edge, _) in sew.centre.iter().enumerate().filter(|(_, c)| c.is_some()) {
            let mut widths = vec![10.0; sew.outline.edges.len()];
            widths[edge] = 0.0;
            let allowances = Allowances {
                widths: &widths,
                centre_x: f64::NAN,
                centre: &[],
            };
            let sewing = Sewing {
                legs: &[],
                free: &vec![false; widths.len()],
            };
            let made = cut_line_with(sew.outline, allowances, sewing, &mut cut_ws, &mut cut);
            let input = LapInput {
                outline: sew.outline,
                cut: &cut,
                edge: u32::try_from(edge).expect("few edges"),
                lap_mm: lap_mm(12.0),
            };
            let done = made
                .is_ok()
                .then(|| lap(&input, &mut ws, &mut out))
                .map(|done| {
                    done.and_then(|()| front_facing(&input, &out, &[], &mut ws, &mut facing))
                });
            println!(
                "pattern/lap: piece {piece}, edge {edge}: {done:?}, {} points of the outline, {} of the cutting line",
                sew.outline.points.len(),
                cut.points.len()
            );
            if done == Some(Ok(())) && found.is_none() {
                found = Some((piece, input.edge, cut.clone()));
            }
        }
    }
    let (piece, edge, cut) = found.expect("a piece of the bodice takes a lap");
    let input = LapInput {
        outline: sewn[piece].outline,
        cut: &cut,
        edge,
        lap_mm: lap_mm(12.0),
    };
    let mut group = c.benchmark_group("pattern");
    group.bench_function("lap", |b| {
        b.iter(|| {
            let done = lap(black_box(&input), &mut ws, &mut out)
                .and_then(|()| front_facing(&input, &out, &[], &mut ws, &mut facing));
            black_box((done.is_ok(), out.cut.points.len(), facing.points.len()))
        });
    });
    group.finish();
}

/// Length of the upper end of a lap that goes down the piece or up it, along its strip, mm:
/// what the neckline has beyond the centre.
fn lap_top_mm(lap: &Lap, downward: bool) -> f64 {
    let [first, near, far] = lap.turns.map(|t| t as usize);
    let end = if downward {
        &lap.strip[first..=near]
    } else {
        &lap.strip[far..]
    };
    end.windows(2).map(|w| w[0].distance(w[1])).sum()
}

fn collar_blouse(c: &mut Criterion) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/golden/camicetta/project.json");
    let json = std::fs::read_to_string(&path).expect("the reference blouse");
    let engine = sim_garment::garment(&json, 44);
    let pieces = sim_garment::Pieces::of(&engine);
    let pattern = &engine.scene().pattern;
    let sides: Vec<Vec<Option<CentreSide>>> = pieces
        .ids
        .iter()
        .map(|id| {
            let piece = pattern.view().pieces.iter().find(|p| p.id == *id);
            let side = |e: &PatternEdgeView| match e.centre {
                Some(c) if c == CurveId::CENTRE_BACK => Some(CentreSide::Back),
                Some(c) if c == CurveId::CENTRE_FRONT => Some(CentreSide::Front),
                _ => None,
            };
            piece.expect("a piece").edges.iter().map(side).collect()
        })
        .collect();
    let sides: Vec<&[Option<CentreSide>]> = sides.iter().map(Vec::as_slice).collect();
    let sewn = pieces.sewn(&engine);
    let list: Vec<RingPiece<'_>> = sewn
        .iter()
        .map(|piece| RingPiece {
            outline: piece.outline,
            centre: piece.centre,
            gather: piece.gather,
            copy: piece.copy,
        })
        .collect();
    let table = pattern.seams();
    let mut found = Rings::new();
    rings(table, &list, &mut found);
    let lap = pattern.laps().held().next().expect("a lap");
    let spec = BandSpec {
        lap_mm: lap_top_mm(&lap.lap, lap.downward),
        ..BandSpec::default()
    };
    // The neckline: the shortest border round the body.
    let mut band = BandPiece::new();
    for (ring, _) in found.closed() {
        let input = BandInput {
            table,
            pieces: &list,
            sides: &sides,
            unopened: &[],
            rings: &found,
            ring,
        };
        let mut other = BandPiece::new();
        let done = waistband(&input, &spec, &mut other);
        if done.is_ok() && (band.parts.is_empty() || other.ring_mm < band.ring_mm) {
            band = other;
        }
    }
    let input = CollarInput {
        band: &band,
        fall_mm: 45.0,
        button_mm: Some(12.0),
    };
    let (mut out, mut stand, mut fall) =
        (CollarPiece::new(), PatternPiece::new(), PatternPiece::new());
    let mut all = |input: &CollarInput<'_>| {
        let done = collar(input, &mut out);
        out.outline(CollarPart::Stand, &mut stand);
        out.outline(CollarPart::Fall, &mut fall);
        let mm = [&stand, &fall].map(|p| p.edges.first().map_or(0.0, |e| 2.0 * e.len_mm));
        (done, mm, stand.points.len() + fall.points.len())
    };
    // Guard: the strip goes past the centre at both ends, and the lengths are those sewn.
    let (done, [on_neck, on_stand], points) = all(&input);
    assert_eq!(done, Ok(()));
    assert!(band.past_both() && band.notches.len() == 5);
    assert!((on_neck - band.len_mm()).abs() < 0.01 && on_stand < band.ring_mm);
    println!(
        "pattern/collar: neckline {:.2} mm, lap {:.3}, stand {on_neck:.2}, fall {on_stand:.2}, \
         {points} points",
        band.ring_mm, band.lap_mm
    );
    let mut group = c.benchmark_group("pattern");
    group.bench_function("collar", |b| b.iter(|| black_box(all(black_box(&input)))));
    group.finish();
}

criterion_group!(
    benches,
    collar_blouse,
    facing_bodice,
    pocket_bag_skirt,
    lap_bodice,
    flatten_bodice_front,
    spread_skirt_front,
    dart_proposal
);
criterion_main!(benches);
