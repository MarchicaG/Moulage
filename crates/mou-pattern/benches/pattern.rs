//! Benchmarks of the pattern pipeline (M2, tappa B), on the real asset.
//! Budgets in `benches/budgets.json`.
//!
//! - `pattern/piece_extract` (M2-T13, budget 1 ms): the mesh of one piece
//!   and its rim from a cut that is already there, with buffers that have
//!   already grown. It is what the engine runs for every piece each time a
//!   line changes, before it compares the piece with the one it had (D39).
//! - `pattern/dart_slit` (M3-T37, provisional budget 1 ms): the same piece
//!   opened along a chain of its edges from its rim to the vertex deepest
//!   inside it, with buffers that have already grown: what a dart proposal
//!   runs for every candidate before it flattens it (M3-T38).
//! - `pattern/flatten_5k` (budget 20 ms): the flattening of a piece the
//!   job has not just seen, up to its preview (M2-T14, M2-T15, M3-T13b):
//!   conformal map, rigid steps until they stop, rim made true, checks;
//!   with the analysis of both matrices, and buffers that have already
//!   grown. What a frame pays for while a line is dragged.
//!   `pattern/flatten_5k_settled` (provisional budget 60 ms): the same all
//!   the way to where the piece settles (the Newton steps of M3-T13b, with
//!   the analysis of their matrix): what the frames after pay for, a unit
//!   at a time, before the piece is no longer `stale`. A made-up piece of 5,000
//!   triangles, the largest of the plan: half a sphere of 200 mm with a
//!   dart, and slivers like those a line leaves in a piece of the body. It
//!   cannot be flattened, so the steps run to their limit: the worst case.
//!   `pattern/flatten_5k_fold` (M3-T13, budget 20 ms): the same for a
//!   piece cut on the fold: half of a cap of that sphere, 5,000 triangles
//!   and slivers as well, with the meridian it was halved along kept straight
//!   ([`FlatShape`]). A curve in space that is straight on the table, with
//!   fabric next to it that cannot be flattened: the worst case again.
//!   `pattern/flatten_bodice_front`, the same on the front of the reference
//!   bodice, is in `benches/benches/pattern_real.rs` (M2-T18): this crate
//!   cannot reach the reference garments, which `mou-core` replays.
//! - `pattern/outline` (M2-T16, provisional budget 1 ms): the outlines of
//!   four flattened pieces of the body and their places on the table, with
//!   buffers that have already grown: what the engine runs after the
//!   flattenings of a garment of four pieces, and, for one piece, at every
//!   frame of a drag. The pieces are the four regions of the bodice below
//!   that are the most like pieces of a garment: disks of 200 to 1,500
//!   triangles that flatten without overlapping and whose outline does not
//!   touch itself where it may not, those with a dart first, then those
//!   with the longest rim: three with darts and some 200 rim points each,
//!   one plain with 70 (the pieces of the reference garments, which this
//!   crate cannot reach, have 250 to 430 rim points each). (Since M3-T13b
//!   one of the four with darts is out: its two darts leave the rim at
//!   one point and settle closed there, three points of the outline in one
//!   place, which the outline welds two by two.)
//! - `pattern/seams` (M2-T21, provisional budget 0.5 ms): the table of the
//!   seams and of the notches of a garment whose outlines are there, with
//!   a table that has already grown: what the engine runs whenever an
//!   outline changes, and at every frame of a drag of a margin or of a
//!   hem. The garment is every region of the bodice below that flattens
//!   into an outline: more pieces, seams and notches than a garment of the
//!   plan has (20 pieces).
//! - `pattern/allowance` (M2-T22, budget 2 ms): the cutting lines of the
//!   four pieces of `pattern/outline`, with seams of 10 mm, a hem of 30
//!   and an edge with no margin on each, and the marks of their notches,
//!   with buffers that have already grown: what the engine runs for a
//!   garment of four pieces when a line changes, and, for one piece, at
//!   every frame of the drag of a margin.
//! - `pattern/fly` (M8, budget 0.02 ms): the facing, the shield and the
//!   topstitching of a fly of 160 mm on the front of the reference trousers at
//!   size 54, the most bent, with buffers that have already grown: what every
//!   frame of the drag of its length does.
//! - `pattern/flounce` (M8, budget 0.05 ms): the rings of a flounce of 80 mm,
//!   twice as full, on the hem of the reference circle skirt at size 54 (six
//!   rings), and their outlines, with buffers that have already grown: what
//!   every frame of the drag of its depth does.
//! - `pattern/hem_fanned` (M7, provisional budget 1 ms): the eight panels of
//!   a long skirt lengthened by 800 mm for a fan of 22.5 degrees each, which
//!   closed would cross: refused, opened to parallel and lengthened again,
//!   what every frame of the drag of that hem does.
//! - `pattern/hem` (M2-T23, provisional budget 0.5 ms): the four outlines
//!   of `pattern/outline`, each copied and lengthened by 400 mm along the
//!   line of its lowest hem (every edge free, as for a piece on its own),
//!   with buffers that have already grown: what the engine runs for a
//!   garment of four pieces at every frame of the drag of a hem, before
//!   the seams and the cutting lines.
//! - `pattern/sheet` (M2-T28, provisional budget 1 ms): the layout of eight
//!   cutting lines of 400 points each, as tall as the pieces of a skirt and
//!   a bodice (250 to 400 mm by 600 to 900), on A4 tiles (three strips tried)
//!   and then on A0, with buffers that have already grown: what the engine
//!   runs when a print is previewed. The lines are made up (a rounded shape
//!   with a waist), not a piece of the body: it is the number of points and
//!   of sheets that costs.
//!
//! The lines are the princess bodice of the benchmarks of the cut
//! (`crates/mou-mesh/benches/cut/bodice.rs`: 19 lines, about 1,000 points)
//! on the neutral body. The piece is the largest of its regions that is a
//! disk with an internal cut: an arm, closed by the armhole, with the end
//! of the shoulder line running onto it. Some 4,000 triangles: four times a
//! piece of the reference garments, about the largest piece of the plan
//! (5,000 triangles), so that the budget is checked where it is tightest.

use std::f64::consts::{FRAC_PI_2, TAU};
use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use glam::{DVec2, DVec3};
use mou_mesh::VertexId;
use mou_mesh::body::BodyAsset;
use mou_mesh::cut::{CutCurve, CutMesh, CutWorkspace, Overlay, cut, overlay};
use mou_pattern::allowance::{
    AllowanceWorkspace, Allowances, CutLine, NotchMark, centre_x, cut_line, notch_marks,
};
use mou_pattern::band::{BandInput, BandPiece, BandSpec, waistband};
use mou_pattern::darts::{SlitWorkspace, slit};
use mou_pattern::flatten::{FlatPiece, FlatShape, FlattenJob};
use mou_pattern::flounce::{FlounceInput, FlouncePiece, flounce};
use mou_pattern::fly::{
    FLY_BENT_MM, FlyInput, FlyWorkspace, fly_facing, fly_shield, fly_stitch, straight_run_mm,
};
use mou_pattern::hem::{HemWorkspace, copy_piece, drop_hem, free_edges, hem_edges};
use mou_pattern::outline::{
    CentreKind, Contact, OutlineWorkspace, PatternEdge, PatternPiece, outline,
};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, RimKind, extract};
use mou_pattern::rings::{RingPiece, Rings, rings};
use mou_pattern::seams::{SeamInput, SeamTable, seams};
use mou_pattern::sheet::table;

// The pieces made by hand of the tests of the flattening.
#[path = "../tests/band_common/mod.rs"]
mod band_common;
#[path = "../tests/flatten_common/mod.rs"]
mod flatten_common;
#[path = "../tests/fly_common/mod.rs"]
mod fly_common;

// Shared with the benchmarks of the cut, which also use the names.
#[allow(dead_code)]
#[path = "../../mou-mesh/benches/cut/bodice.rs"]
mod bodice;

/// The asset under version control.
const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

/// The bodice cut on the neutral body.
fn bodice_cut(asset: &BodyAsset) -> CutMesh {
    let topo = &asset.topology;
    let pos = asset.neutral.as_slice();
    let lines = bodice::bodice_lines(asset, pos);
    let curves: Vec<CutCurve<'_>> = lines
        .iter()
        .zip(0..)
        .map(|(line, key)| CutCurve {
            key,
            path: &line.path,
        })
        .collect();
    let mut ws = CutWorkspace::new();
    let mut ov = Overlay::new();
    let mut mesh = CutMesh::new();
    overlay(topo, &curves, &mut ws, &mut ov);
    assert!(ov.defects().is_empty(), "lines that do not cut");
    assert_eq!(cut(topo, pos, &ov, &mut ws, &mut mesh), Ok(()));
    mesh
}

fn piece_extract(c: &mut Criterion) {
    let asset = BodyAsset::decode(ASSET).expect("the versioned asset decodes");
    let mesh = bodice_cut(&asset);
    let mut ws = PieceWorkspace::new();
    let mut piece = PieceMesh::new();

    // The piece: of the regions that are disks with an internal cut, the
    // one with the most triangles.
    let lips = |piece: &PieceMesh| {
        piece
            .rim_arcs
            .iter()
            .filter(|arc| arc.kind == RimKind::Dart)
            .count()
    };
    let region = (0..mesh.region_count)
        .filter(|&r| extract(&mesh, r, &mut ws, &mut piece).is_ok() && lips(&piece) > 0)
        .max_by_key(|&r| mesh.region_faces(r).len())
        .expect("a piece with an internal cut");
    assert_eq!(extract(&mesh, region, &mut ws, &mut piece), Ok(()));
    // Guard: the benchmark must measure a large piece, with vertices to
    // divide along a cut.
    let (faces, vertices) = (piece.topo.face_count(), piece.topo.vertex_count());
    assert!((3000..6000).contains(&faces), "{faces} triangles");
    assert_eq!(lips(&piece), 2, "the two lips of one cut");
    let mut sources = piece.source.clone();
    sources.sort_unstable();
    sources.dedup();
    assert!(sources.len() < vertices as usize, "no vertex is divided");

    let mut group = c.benchmark_group("pattern");
    group.bench_function("piece_extract", |b| {
        b.iter(|| {
            let result = extract(black_box(&mesh), black_box(region), &mut ws, &mut piece);
            black_box((result.is_ok(), piece.rim.len()))
        });
    });
    group.finish();
}

/// The chain of edges of `piece` from its rim to the vertex deepest inside
/// it (the most edges from the rim), by the shortest way, with its mouth
/// off the lips of the darts the piece has.
fn deepest_chain(piece: &PieceMesh) -> Vec<u32> {
    const UNSEEN: u32 = u32::MAX;
    let topo = &piece.topo;
    let n = topo.vertex_count() as usize;
    let (mut depth, mut parent) = (vec![UNSEEN; n], vec![UNSEEN; n]);
    let mut queue = std::collections::VecDeque::new();
    // From every vertex of the rim; those of the lips go nowhere.
    for (i, arc) in piece.rim_arcs.iter().enumerate() {
        let lip = arc.kind == RimKind::Dart;
        for v in piece.arc_vertices(i) {
            depth[v as usize] = 0;
            parent[v as usize] = if lip { v } else { UNSEEN };
        }
    }
    queue.extend(piece.rim.iter().filter(|&&v| parent[v as usize] == UNSEEN));
    let mut deepest = None;
    while let Some(v) = queue.pop_front() {
        deepest = Some(v);
        for w in topo.neighbors(VertexId(v)) {
            if depth[w.index()] == UNSEEN {
                depth[w.index()] = depth[v as usize] + 1;
                parent[w.index()] = v;
                queue.push_back(w.0);
            }
        }
    }
    let mut path = vec![deepest.expect("a vertex")];
    while depth[path[path.len() - 1] as usize] > 0 {
        path.push(parent[path[path.len() - 1] as usize]);
    }
    path.reverse();
    path
}

fn dart_slit(c: &mut Criterion) {
    let asset = BodyAsset::decode(ASSET).expect("the versioned asset decodes");
    let mesh = bodice_cut(&asset);
    let mut ws = PieceWorkspace::new();
    let mut piece = PieceMesh::new();
    // The piece of `pattern/piece_extract`.
    let lips = |piece: &PieceMesh| {
        piece
            .rim_arcs
            .iter()
            .filter(|arc| arc.kind == RimKind::Dart)
            .count()
    };
    let region = (0..mesh.region_count)
        .filter(|&r| extract(&mesh, r, &mut ws, &mut piece).is_ok() && lips(&piece) > 0)
        .max_by_key(|&r| mesh.region_faces(r).len())
        .expect("a piece with an internal cut");
    assert_eq!(extract(&mesh, region, &mut ws, &mut piece), Ok(()));
    let path = deepest_chain(&piece);
    // Guard: a large piece and a chain of many edges, as long as any dart.
    let faces = piece.topo.face_count();
    assert!((3000..6000).contains(&faces), "{faces} triangles");
    assert!(path.len() > 10, "{} vertices", path.len());

    let mut slit_ws = SlitWorkspace::new();
    let mut opened = PieceMesh::new();
    let found = slit(&piece, &path, &mut slit_ws, &mut opened).expect("a slit");
    assert_eq!(opened.rim.len(), piece.rim.len() + 2 * (path.len() - 1));
    assert!(opened.is_dart_lip(found.lips[0] as usize));
    // It flattens as a piece does.
    let mut pos: Vec<DVec3> = Vec::new();
    opened.positions(&asset.topology, asset.neutral.as_slice(), &mut pos);
    let mut job = FlattenJob::new();
    assert_eq!(job.start(&opened, &pos, None), Ok(()));

    let mut group = c.benchmark_group("pattern");
    group.bench_function("dart_slit", |b| {
        b.iter(|| {
            let result = slit(
                black_box(&piece),
                black_box(&path),
                &mut slit_ws,
                &mut opened,
            );
            black_box((result.is_ok(), opened.rim.len()))
        });
    });
    group.finish();
}

/// Runs the flattening of `mesh` at `pos`, with the rim arcs `straight` kept
/// on a line, as benchmark `pattern/<name>`: every time as a piece the job
/// has not just seen, with buffers that have already grown. Up to the
/// preview (the rigid steps, the rim made true, the checks: what a frame
/// pays for), or, with `settled`, all the way to where the piece settles.
fn bench_flatten(
    c: &mut Criterion,
    name: &str,
    mesh: &PieceMesh,
    pos: &[DVec3],
    straight: &[u32],
    settled: bool,
) {
    let mut job = FlattenJob::new();
    let shape = FlatShape { straight };
    let run = |job: &mut FlattenJob| {
        job.workspace().forget();
        let started = job.start_shaped(black_box(mesh), black_box(pos), None, shape);
        let done = if settled {
            job.advance(u32::MAX)
        } else {
            job.preview(u32::MAX)
        };
        (started.is_ok(), done)
    };
    // Guard: the flattening is there, it is of the whole piece, and it got
    // as far as the benchmark says.
    assert_eq!(run(&mut job), (true, true), "{name}");
    assert_eq!(job.flat().uv.len(), pos.len());
    assert_eq!(job.flat().sigma.len(), mesh.topo.face_count() as usize);
    assert_eq!(job.stats().straight == 0, straight.is_empty());
    assert_eq!(job.stats().settled, settled, "{name}: {:?}", job.stats());
    println!(
        "pattern/{name}: {} triangles, {:?}, issue {:?}",
        mesh.topo.face_count(),
        job.stats(),
        job.flat().issue
    );
    let mut group = c.benchmark_group("pattern");
    group.bench_function(name, |b| {
        b.iter(|| {
            let done = run(&mut job);
            black_box((done, job.flat().uv.len()))
        });
    });
    group.finish();
}

fn flatten_5k(c: &mut Criterion) {
    // Half a sphere: 37 rings of 64 sectors and a dart 18 rings long, then
    // 164 points next to a vertex, each of which divides a triangle in
    // three and leaves two slivers. The rim: the two lips of the dart and
    // the equator in four quarters.
    let (rings, sectors, radius) = (37, 64, 200.0);
    let at = |r: f64, s: f64| {
        let from_pole = FRAC_PI_2 * r / f64::from(rings);
        let around = TAU * (s % f64::from(sectors)) / f64::from(sectors);
        radius
            * DVec3::new(
                from_pole.sin() * around.cos(),
                from_pole.sin() * around.sin(),
                from_pole.cos(),
            )
    };
    let dome = flatten_common::polar(rings, sectors, true, 18, at);
    let sample = flatten_common::with_slivers(dome, 1, 164, 1e-4, 0.5);
    let corners = [
        at(f64::from(rings), 0.0),
        at(f64::from(rings - 18), 0.0),
        at(f64::from(rings), 16.0),
        at(f64::from(rings), 32.0),
        at(f64::from(rings), 48.0),
    ];
    let mesh = flatten_common::with_arcs(sample.mesh(), &sample.pos, &corners);
    assert_eq!(mesh.topo.face_count(), 5000);
    assert_eq!(mesh.rim_arcs.len(), 6);
    assert_eq!(
        mesh.rim_arcs
            .iter()
            .filter(|arc| arc.kind == RimKind::Dart)
            .count(),
        2
    );
    bench_flatten(c, "flatten_5k", &mesh, &sample.pos, &[], false);
    bench_flatten(c, "flatten_5k_settled", &mesh, &sample.pos, &[], true);
    if std::env::var_os("MOU_FLATTEN_PROFILE").is_some() {
        profile::flatten("flatten_5k", &mesh, &sample.pos, &[]);
    }
}

fn flatten_5k_fold(c: &mut Criterion) {
    // Half of a cap of the sphere of `flatten_5k`: the same 37 rings of 64
    // sectors, over half a turn and down to 60 degrees from the pole, cut
    // open from the edge to the pole and down again along the meridian the
    // cap was halved by, and the same 164 points that leave slivers. The
    // rim: the edge of the cap in two quarters, and that meridian, an arc
    // of 419 mm through the pole, which is the centre of the piece and is
    // kept straight. (Not down to the equator: half of half a sphere is a
    // lune, with a centre as long as the rest of its rim between the same
    // two points. Flat, with the centre straight, it would have no area:
    // no pattern has the rim of that piece.)
    let (rings, sectors, radius) = (37, 64, 200.0);
    let at = |r: f64, s: f64| {
        let from_pole = FRAC_PI_2 * r / f64::from(rings) * (2.0 / 3.0);
        let around = 0.5 * TAU * s / f64::from(sectors);
        // The pole forward and the meridian in the plane x = 0, as the
        // centre front is on the body: its two ends are one above the
        // other.
        radius
            * DVec3::new(
                from_pole.sin() * around.sin(),
                -from_pole.sin() * around.cos(),
                from_pole.cos(),
            )
    };
    let dome = flatten_common::polar(rings, sectors, true, rings + 1, at);
    let sample = flatten_common::with_slivers(dome, 1, 164, 1e-4, 0.5);
    let corners = [
        at(f64::from(rings), 0.0),
        at(f64::from(rings), 32.0),
        at(f64::from(rings), 64.0),
    ];
    let mesh = flatten_common::with_arcs(sample.mesh(), &sample.pos, &corners);
    assert_eq!(mesh.topo.face_count(), 5000);
    assert_eq!(mesh.rim_arcs.len(), 3);
    // The centre: the arc through the pole, 2 x 37 edges.
    let pole = at(0.0, 0.0);
    let centre = (0..mesh.rim_arcs.len())
        .find(|&arc| {
            mesh.arc_vertices(arc)
                .any(|v| sample.pos[v as usize] == pole)
        })
        .expect("a meridian through the pole");
    assert_eq!(mesh.rim_arcs[centre].len(), 74);
    let centre = [u32::try_from(centre).expect("few arcs")];
    bench_flatten(c, "flatten_5k_fold", &mesh, &sample.pos, &centre, false);
    if std::env::var_os("MOU_FLATTEN_PROFILE").is_some() {
        profile::flatten("flatten_5k_fold", &mesh, &sample.pos, &centre);
    }
}

/// The time of `pattern/flatten_5k` phase by phase (M3-T05): run the
/// benchmark with `MOU_FLATTEN_PROFILE=1`. The phases are the `tracing`
/// spans of the flattening, timed by a subscriber that only adds up. A
/// span counts all that runs inside it: `flatten_start` holds `flatten`
/// (the conformal map, with its `lscm_*`) and the `arap_*` of the set-up;
/// `flatten_advance` holds the `arap_*` of the steps, `rim_close` and
/// `flatten_checks`.
mod profile {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use glam::DVec3;
    use mou_pattern::flatten::{FlatShape, FlattenJob};
    use mou_pattern::piece::PieceMesh;
    use tracing::span::{Attributes, Id, Record};
    use tracing::{Event, Metadata, Subscriber};

    /// Runs of the flattening that are added up.
    const RUNS: u32 = 200;

    #[derive(Default)]
    struct Phases {
        /// Per span name: time inside, times entered, when it was entered.
        rows: Vec<(&'static str, Duration, u64, Option<Instant>)>,
    }

    /// Adds up the time spent in every span, by name. A span is known by
    /// the place of its name in the table, plus one.
    #[derive(Default)]
    struct Timer(Mutex<Phases>);

    impl Subscriber for Timer {
        fn enabled(&self, _: &Metadata<'_>) -> bool {
            true
        }
        fn new_span(&self, span: &Attributes<'_>) -> Id {
            let name = span.metadata().name();
            let mut phases = self.0.lock().expect("one thread");
            let at = phases
                .rows
                .iter()
                .position(|row| row.0 == name)
                .unwrap_or_else(|| {
                    phases.rows.push((name, Duration::ZERO, 0, None));
                    phases.rows.len() - 1
                });
            Id::from_u64(at as u64 + 1)
        }
        fn record(&self, _: &Id, _: &Record<'_>) {}
        fn record_follows_from(&self, _: &Id, _: &Id) {}
        fn event(&self, _: &Event<'_>) {}
        fn enter(&self, span: &Id) {
            let mut phases = self.0.lock().expect("one thread");
            #[allow(clippy::cast_possible_truncation)]
            let row = &mut phases.rows[span.into_u64() as usize - 1];
            row.3 = Some(Instant::now());
        }
        fn exit(&self, span: &Id) {
            let now = Instant::now();
            let mut phases = self.0.lock().expect("one thread");
            #[allow(clippy::cast_possible_truncation)]
            let row = &mut phases.rows[span.into_u64() as usize - 1];
            if let Some(since) = row.3.take() {
                row.1 += now - since;
                row.2 += 1;
            }
        }
    }

    pub fn flatten(name: &str, mesh: &PieceMesh, pos: &[DVec3], straight: &[u32]) {
        let shape = FlatShape { straight };
        // Without the subscriber: the least and the middle of the runs. On
        // a machine that is doing something else the least is the number
        // to compare.
        let mut job = FlattenJob::new();
        let mut runs: Vec<Duration> = (0..RUNS)
            .map(|_| {
                let started = Instant::now();
                job.workspace().forget();
                assert_eq!(job.start_shaped(mesh, pos, None, shape), Ok(()));
                assert!(job.advance(u32::MAX));
                started.elapsed()
            })
            .collect();
        runs.sort_unstable();
        println!(
            "profile pattern/{name}: least {:.3} ms, middle {:.3} ms of {RUNS} runs",
            runs[0].as_secs_f64() * 1e3,
            runs[runs.len() / 2].as_secs_f64() * 1e3
        );
        let timer = std::sync::Arc::new(Timer::default());
        let started = Instant::now();
        tracing::subscriber::with_default(timer.clone(), || {
            for _ in 0..RUNS {
                job.workspace().forget();
                assert_eq!(job.start_shaped(mesh, pos, None, shape), Ok(()));
                assert!(job.advance(u32::MAX));
            }
        });
        let whole = started.elapsed();
        let per_run = |d: Duration| d.as_secs_f64() * 1e3 / f64::from(RUNS);
        println!("profile pattern/{name}: {:.3} ms a run", per_run(whole));
        println!(
            "  {:<16} {:>9} {:>7} {:>8}",
            "span", "ms/run", "%", "per run"
        );
        let phases = timer.0.lock().expect("one thread");
        for &(span, time, entered, _) in &phases.rows {
            #[allow(clippy::cast_precision_loss)]
            let each = entered as f64 / f64::from(RUNS);
            println!(
                "  {span:<16} {:>9.3} {:>6.1}% {each:>8.1}",
                per_run(time),
                100.0 * time.as_secs_f64() / whole.as_secs_f64(),
            );
        }
    }
}

/// The four regions of the bodice that are the most like pieces of a
/// garment: region, mesh, positions on the body, flattening. The longest
/// rims among those that flatten without a warning, with and without darts.
fn garment_pieces(asset: &BodyAsset) -> Vec<(u32, PieceMesh, Vec<DVec3>, FlatPiece)> {
    let mesh = bodice_cut(asset);
    let mut ws = PieceWorkspace::new();
    let mut job = FlattenJob::new();
    let (mut outline_ws, mut printed) = (OutlineWorkspace::new(), PatternPiece::new());
    let mut found: Vec<(bool, u32, PieceMesh, Vec<DVec3>, FlatPiece)> = Vec::new();
    for region in 0..mesh.region_count {
        let mut piece = PieceMesh::new();
        if extract(&mesh, region, &mut ws, &mut piece).is_err()
            || !(200..1500).contains(&piece.topo.face_count())
        {
            continue;
        }
        let mut pos: Vec<DVec3> = Vec::new();
        piece.positions(&asset.topology, asset.neutral.as_slice(), &mut pos);
        if job.start(&piece, &pos, None).is_err() || !job.advance(u32::MAX) {
            continue;
        }
        let flat = job.flat().clone();
        if flat.issue.is_some_and(|issue| issue.blocks_print()) {
            continue;
        }
        // Nor one whose outline touches itself where it may not: two of
        // the regions have two darts that leave the rim at one point, and
        // settle with both closed there: three points of the outline in
        // one place, which the outline, that welds them two by two, calls
        // a crossing.
        outline(&piece, &flat, &mut outline_ws, &mut printed);
        if printed.contact == Contact::Crossing {
            continue;
        }
        let plain = !piece.rim_arcs.iter().any(|arc| arc.kind == RimKind::Dart);
        found.push((plain, region, piece, pos, flat));
    }
    // By decreasing length of the rim, the lower region first on a tie: the
    // choice follows what the pieces are, not where they stand in the list.
    found.sort_by_key(|piece| (std::cmp::Reverse(piece.2.rim.len()), piece.1));
    found.truncate(4);
    assert_eq!(found.len(), 4, "four pieces of the bodice");
    assert!(
        found.iter().any(|piece| piece.0) && found.iter().any(|piece| !piece.0),
        "at least one piece with a dart and one without"
    );
    found
        .into_iter()
        .map(|(_, region, piece, pos, flat)| (region, piece, pos, flat))
        .collect()
}

fn outline_and_table(c: &mut Criterion) {
    let asset = BodyAsset::decode(ASSET).expect("the versioned asset decodes");
    let found = garment_pieces(&asset);

    let mut outline_ws = OutlineWorkspace::new();
    let mut outlines = vec![PatternPiece::new(); 4];
    let mut places = Vec::new();
    // Guard: real outlines, of rims as long as those of a garment.
    let mut rim = 0;
    let mut points = 0;
    for ((region, piece, _, flat), out) in found.iter().zip(&mut outlines) {
        outline(piece, flat, &mut outline_ws, out);
        assert_ne!(out.contact, Contact::Crossing, "region {region}");
        println!(
            "pattern/outline: region {region}, {} triangles, {} rim points, {} in the outline, \
             {} edges, {:?}",
            piece.topo.face_count(),
            piece.rim.len(),
            out.points.len() - 1,
            out.edges.len(),
            out.contact
        );
        rim += piece.rim.len();
        points += out.points.len() - 1;
    }
    // The bodice has two large pieces and small ones (the golden garments
    // have 250-432 rim points a piece): four of them make some 550.
    assert!((450..4000).contains(&rim), "{rim} rim points");
    assert!(points < 3 * rim / 4, "{points} points of {rim}");

    let mut group = c.benchmark_group("pattern");
    group.bench_function("outline", |b| {
        b.iter(|| {
            for ((_, piece, _, flat), out) in found.iter().zip(&mut outlines) {
                outline(black_box(piece), black_box(flat), &mut outline_ws, out);
            }
            let refs = [&outlines[0], &outlines[1], &outlines[2], &outlines[3]];
            let size = table(black_box(&refs), 15.0, &mut places);
            black_box((size, places.len(), outlines[3].points.len()))
        });
    });
    group.finish();
}

fn seam_table(c: &mut Criterion) {
    let asset = BodyAsset::decode(ASSET).expect("the versioned asset decodes");
    let mesh = bodice_cut(&asset);
    let mut ws = PieceWorkspace::new();
    let mut job = FlattenJob::new();
    let mut outline_ws = OutlineWorkspace::new();
    let mut pos: Vec<DVec3> = Vec::new();
    // Every region that can be a piece of fabric: region, mesh, outline.
    let mut found: Vec<(u32, PieceMesh, PatternPiece)> = Vec::new();
    for region in 0..mesh.region_count {
        let mut piece = PieceMesh::new();
        if extract(&mesh, region, &mut ws, &mut piece).is_err() || piece.topo.face_count() > 5000 {
            continue;
        }
        piece.positions(&asset.topology, asset.neutral.as_slice(), &mut pos);
        if job.start(&piece, &pos, None).is_err() || !job.advance(u32::MAX) {
            continue;
        }
        let mut printed = PatternPiece::new();
        outline(&piece, job.flat(), &mut outline_ws, &mut printed);
        if !printed.is_empty() {
            found.push((region, piece, printed));
        }
    }
    let inputs: Vec<SeamInput<'_>> = found
        .iter()
        .map(|(region, mesh, outline)| SeamInput {
            id: *region,
            region: *region,
            mesh,
            outline,
            base: outline,
            centre: &[],
            fullness: &[],
        })
        .collect();
    let mut table = SeamTable::new();
    seams(&inputs, &mut table);
    println!(
        "pattern/seams: {} pieces, {} edges, {} seams in {} runs, {} notches",
        inputs.len(),
        found.iter().map(|piece| piece.2.edges.len()).sum::<usize>(),
        table.seams.len(),
        table.runs.len(),
        table.notches.len()
    );
    // Guard: a garment at least as large as the largest of the plan.
    assert!(inputs.len() >= 10, "{} pieces", inputs.len());
    assert!(table.seams.len() >= 20, "{} seams", table.seams.len());
    assert!(table.notches.len() >= 20, "{} notches", table.notches.len());

    let mut group = c.benchmark_group("pattern");
    group.bench_function("seams", |b| {
        b.iter(|| {
            seams(black_box(&inputs), &mut table);
            black_box((table.seams.len(), table.notches.len()))
        });
    });
    // The rings of its free border, every piece cut twice.
    let pieces: Vec<RingPiece<'_>> = found
        .iter()
        .map(|(_, _, outline)| RingPiece {
            outline,
            centre: &[],
            gather: &[],
            copy: true,
        })
        .collect();
    let mut border = Rings::new();
    group.bench_function("rings", |b| {
        b.iter(|| {
            rings(black_box(&table), black_box(&pieces), &mut border);
            black_box(border.rings.len())
        });
    });
    group.finish();
}

/// The straight waistband of a skirt of twelve panels a side, each with a
/// dart: what a drag of its height makes again.
fn band(c: &mut Criterion) {
    let panel = band_common::Panel {
        waist: 40.0,
        flare: 60.0,
        dart: 10.0,
        gather: 1.0,
    };
    let cut = band_common::Skirt {
        panels: vec![panel; 12],
        front: CentreKind::Fold,
        back: CentreKind::Seam,
    }
    .cut();
    let (pieces, sides) = (cut.pieces(), cut.sides());
    let input = BandInput {
        table: &cut.table,
        pieces: &pieces,
        sides: &sides,
        unopened: &[],
        rings: &cut.rings,
        ring: cut.ring_of(2),
    };
    let spec = BandSpec::default();
    let mut out = BandPiece::new();
    waistband(&input, &spec, &mut out).expect("a band");
    let edges = cut.rings.edges_of(input.ring).len();
    println!("pattern/band: {edges} edges, {} notches", out.notches.len());
    // Guard: more edges than any waist of the plan.
    assert!(edges >= 48, "{edges} edges");
    c.bench_function("pattern/band", |b| {
        b.iter(|| {
            let done = waistband(black_box(&input), black_box(&spec), &mut out);
            black_box((done, out.notches.len()))
        });
    });
}

fn fly(c: &mut Criterion) {
    let fronts = fly_common::trousers();
    let (size, front) = &fronts[fronts.len() - 1];
    let input = FlyInput {
        outline: front,
        edge: 0,
        open_mm: [0.0, 160.0],
        top_first: true,
        over_is_copy: true,
    };
    let (mut ws, mut facing) = (FlyWorkspace::new(), PatternPiece::new());
    let (mut shield, mut stitch) = (PatternPiece::new(), Vec::new());
    // Guard: the facing is there.
    assert_eq!(fly_facing(&input, &mut ws, &mut facing), Ok(()));
    println!(
        "pattern/fly: size {size}, {} points of a front of {}, straight for {:.0} mm",
        facing.points.len(),
        front.points.len(),
        straight_run_mm(front, 0, true, FLY_BENT_MM)
    );
    c.bench_function("pattern/fly", |b| {
        b.iter(|| {
            let run = straight_run_mm(black_box(front), 0, true, FLY_BENT_MM);
            let done = fly_facing(black_box(&input), &mut ws, &mut facing);
            fly_stitch(black_box(&input), &mut stitch);
            let fold = fly_shield(black_box(160.0), &mut shield);
            black_box((run, done, facing.points.len(), stitch.len(), fold))
        });
    });
}

fn rings_of_a_flounce(c: &mut Criterion) {
    let input = FlounceInput {
        stretches_mm: &[658.6, 658.6, 658.6, 658.6],
        closed: true,
        tapered: [false; 2],
        depth_mm: 80.0,
        fullness: 2.0,
        sheet_mm: DVec2::new(811.0, 1159.0),
    };
    let (mut piece, mut ring) = (FlouncePiece::new(), PatternPiece::new());
    let mut all = |input: &FlounceInput<'_>| {
        let done = flounce(input, &mut piece);
        let mut points = 0;
        for part in 0..piece.parts().len() {
            piece.outline(part, &mut ring);
            points += ring.points.len();
        }
        (done, piece.parts().len(), points)
    };
    // Guard: the rings are there.
    let (done, rings, points) = all(&input);
    assert_eq!((done, rings), (Ok(()), 6));
    println!("pattern/flounce: {rings} rings, {points} points");
    c.bench_function("pattern/flounce", |b| {
        b.iter(|| black_box(all(black_box(&input))));
    });
}

#[allow(clippy::too_many_lines)]
fn allowance(c: &mut Criterion) {
    let asset = BodyAsset::decode(ASSET).expect("the versioned asset decodes");
    let found = garment_pieces(&asset);
    let mut outline_ws = OutlineWorkspace::new();
    let outlines: Vec<PatternPiece> = found
        .iter()
        .map(|(_, piece, _, flat)| {
            let mut out = PatternPiece::new();
            outline(piece, flat, &mut outline_ws, &mut out);
            out
        })
        .collect();
    let inputs: Vec<SeamInput<'_>> = found
        .iter()
        .zip(&outlines)
        .map(|((region, mesh, _, _), outline)| SeamInput {
            id: *region,
            region: *region,
            mesh,
            outline,
            base: outline,
            centre: &[],
            fullness: &[],
        })
        .collect();
    let mut table = SeamTable::new();
    seams(&inputs, &mut table);
    // Seams of 10 mm; on each piece the longest edge is a hem of 30 and
    // the next has no margin.
    let widths: Vec<Vec<f64>> = outlines
        .iter()
        .map(|piece| {
            let mut by_length: Vec<usize> = (0..piece.edges.len())
                .filter(|&e| piece.edges[e].kind != RimKind::Dart)
                .collect();
            by_length.sort_by(|&a, &b| piece.edges[b].len_mm.total_cmp(&piece.edges[a].len_mm));
            let mut widths = vec![10.0; piece.edges.len()];
            widths[by_length[0]] = 30.0;
            widths[by_length[1]] = 0.0;
            widths
        })
        .collect();
    let centres: Vec<f64> = found
        .iter()
        .zip(&outlines)
        .map(|((_, mesh, pos, _), piece)| centre_x(mesh, pos, piece))
        .collect();

    let mut ws = AllowanceWorkspace::new();
    let mut lines = vec![CutLine::new(); 4];
    let mut marks: Vec<NotchMark> = Vec::new();
    // Guard: real cutting lines, with caps and notches.
    let (mut points, mut caps, mut notches) = (0, 0, 0);
    for (p, piece) in outlines.iter().enumerate() {
        let allowances = Allowances {
            widths: &widths[p],
            centre_x: centres[p],
            centre: &[],
        };
        cut_line(piece, allowances, &mut ws, &mut lines[p]).expect("a cutting line");
        notch_marks(
            piece,
            &widths[p],
            &lines[p],
            table.notches_of(p),
            &mut marks,
        );
        println!(
            "pattern/allowance: region {}, {} points in the outline, {} edges, {} in the \
             cutting line, {} caps, {} notches",
            found[p].0,
            piece.points.len() - 1,
            piece.edges.len(),
            lines[p].points.len() - 1,
            lines[p].darts.len(),
            marks.len()
        );
        points += lines[p].points.len() - 1;
        caps += lines[p].darts.len();
        notches += marks.len();
    }
    assert!(points >= 150, "{points} points");
    // The darts of these pieces close on the outline (welded): no caps.
    let _ = caps;
    assert!(notches >= 4, "{notches} notches");

    let mut group = c.benchmark_group("pattern");
    group.bench_function("allowance", |b| {
        b.iter(|| {
            let mut count = 0;
            for (p, piece) in outlines.iter().enumerate() {
                let allowances = Allowances {
                    widths: black_box(&widths[p]),
                    centre_x: centres[p],
                    centre: &[],
                };
                let made = cut_line(black_box(piece), allowances, &mut ws, &mut lines[p]);
                notch_marks(
                    piece,
                    &widths[p],
                    &lines[p],
                    table.notches_of(p),
                    &mut marks,
                );
                count += usize::from(made.is_ok()) + marks.len();
            }
            black_box((count, lines[3].points.len()))
        });
    });
    group.finish();
}

fn hem(c: &mut Criterion) {
    /// The drop of the benchmark, mm: a skirt from the hips to the calf.
    const DROP_MM: f64 = 400.0;
    let asset = BodyAsset::decode(ASSET).expect("the versioned asset decodes");
    let found = garment_pieces(&asset);
    let mut outline_ws = OutlineWorkspace::new();
    let outlines: Vec<PatternPiece> = found
        .iter()
        .map(|(_, piece, _, flat)| {
            let mut out = PatternPiece::new();
            outline(piece, flat, &mut outline_ws, &mut out);
            out
        })
        .collect();
    // Every piece on its own: nothing is sewn to it. Its hem is along the
    // line of the lowest of its edges that can be one.
    let mut hems = Vec::new();
    let pieces: Vec<(Vec<bool>, u32)> = outlines
        .iter()
        .map(|piece| {
            let mut free = Vec::new();
            free_edges(piece, &[], &mut free);
            hem_edges(piece, &free, &mut hems);
            let height = |e: usize| {
                let points = piece.edge_points(e);
                points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max)
            };
            let lowest = (0..piece.edges.len())
                .filter(|&e| hems[e])
                .max_by(|&a, &b| height(a).total_cmp(&height(b)))
                .expect("a hem on every piece");
            (free, piece.edges[lowest].curve)
        })
        .collect();

    let mut ws = HemWorkspace::new();
    let mut long = vec![PatternPiece::new(); 4];
    // Guard: every piece is lengthened, with edges continued to its hem.
    for (p, piece) in outlines.iter().enumerate() {
        copy_piece(piece, &mut long[p]);
        let done = drop_hem(&mut long[p], &pieces[p].0, pieces[p].1, DROP_MM, &mut ws);
        println!(
            "pattern/hem: region {}, {} points in the outline, {} edges, line {}: {done:?}, \
             {} points",
            found[p].0,
            piece.points.len() - 1,
            piece.edges.len(),
            pieces[p].1,
            long[p].points.len() - 1
        );
        let done = done.expect("a longer piece");
        assert!(done.hems >= 1 && done.prolonged >= 2, "{done:?}");
        assert_ne!(long[p].contact, Contact::Crossing);
    }

    let mut group = c.benchmark_group("pattern");
    group.bench_function("hem", |b| {
        b.iter(|| {
            let mut count = 0;
            for (p, piece) in outlines.iter().enumerate() {
                copy_piece(black_box(piece), &mut long[p]);
                let done = drop_hem(
                    &mut long[p],
                    black_box(&pieces[p].0),
                    pieces[p].1,
                    black_box(DROP_MM),
                    &mut ws,
                );
                count += done.map_or(0, |done| done.prolonged);
            }
            black_box((count, long[3].points.len()))
        });
    });
    group.finish();
}

/// Eight panels opened before they are lengthened (`mou_pattern::fanned`).
fn hem_fanned(c: &mut Criterion) {
    use mou_pattern::fanned::drop_hem_fanned;
    use mou_pattern::spread::{Rigid, SpreadWorkspace};
    const HEM: u32 = 11;
    /// Points of the waist and of the hem of a panel, as those flattened.
    const SEGMENTS: u32 = 12;
    let region = RimKind::Seam { region: 9 };
    let panel = |waist: f64| {
        let (hem, drop) = (0.93 * waist, 40.0);
        let left = 0.5 * (waist - hem);
        let mut points = vec![glam::DVec2::ZERO];
        let row = |from: f64, to: f64, y: f64| {
            (0..=SEGMENTS).map(move |k| {
                let t = f64::from(k) / f64::from(SEGMENTS);
                let sag = 12.0 * t * (1.0 - t);
                glam::DVec2::new(from + (to - from) * t, y + sag)
            })
        };
        points.extend(row(left, left + hem, drop));
        points.extend(row(waist, 0.0, 0.0));
        let n = SEGMENTS as usize;
        let mut piece = PatternPiece::new();
        let small = |k: usize| u32::try_from(k).expect("a small outline");
        let mut at = 0;
        for (n, curve) in [(1, 10), (n, HEM), (1, 12), (n, 13)] {
            let line = &points[at..=at + n];
            piece.edges.push(PatternEdge {
                line: small(at)..small(at + n + 1),
                kind: region,
                arc: curve,
                curve,
                len_mm: line.windows(2).map(|w| w[0].distance(w[1])).sum(),
            });
            at += n;
        }
        piece.rim_at = (0..points.len()).map(|k| 16 * small(k)).collect();
        piece.points = points;
        piece
    };
    let panels: Vec<PatternPiece> = (0..8_u32)
        .map(|k| panel(80.0 + 10.0 * f64::from(k)))
        .collect();
    let (mut hem, mut opening) = (HemWorkspace::new(), SpreadWorkspace::new());
    let mut long = PatternPiece::new();
    let mut lengthen = |piece: &PatternPiece| {
        copy_piece(piece, &mut long);
        let free = [false, true, false, true];
        let rigid = Rigid::default();
        let fan = Some(22.5);
        drop_hem_fanned(
            &mut long,
            &free,
            &[],
            HEM,
            800.0,
            fan,
            rigid,
            &mut hem,
            &mut opening,
        )
    };
    // Guard: every panel is opened first.
    for piece in &panels {
        let made = lengthen(piece);
        assert!(made.done.is_ok() && made.opened_deg > 0.0, "{made:?}");
    }
    let mut group = c.benchmark_group("pattern");
    group.bench_function("hem_fanned", |b| {
        b.iter(|| {
            for piece in &panels {
                black_box(lengthen(black_box(piece)).opened_deg);
            }
        });
    });
    group.finish();
}

fn sheet(c: &mut Criterion) {
    use mou_pattern::sheet::{Paper, PrintPiece, Sheet, SheetWorkspace, layout};
    const POINTS: u32 = 400;
    let cuts: Vec<CutLine> = (0..8_u32)
        .map(|k| {
            let (w, h) = (250.0 + 20.0 * f64::from(k), 600.0 + 40.0 * f64::from(k));
            let mut ring: Vec<glam::DVec2> = (0..POINTS)
                .map(|i| {
                    let a = TAU * f64::from(i) / f64::from(POINTS);
                    let waist = 1.0 - 0.15 * (2.0 * a).cos();
                    glam::DVec2::new(w / 2.0 * (1.0 + a.cos() * waist), h / 2.0 * (1.0 + a.sin()))
                })
                .collect();
            ring.push(ring[0]);
            let mut cut = CutLine::new();
            cut.bbox = [glam::DVec2::ZERO, glam::DVec2::new(w, h)];
            cut.points = ring;
            cut
        })
        .collect();
    let outline = PatternPiece::new();
    let pieces: Vec<PrintPiece<'_>> = cuts
        .iter()
        .map(|cut_line| PrintPiece {
            piece: &outline,
            cut_line,
            notches: &[],
            name: "piece",
            mirrored_pair: false,
            centre: &[],
            gather: &[],
        })
        .collect();
    let mut ws = SheetWorkspace::new();
    let mut out = Sheet::new();
    for paper in [Paper::A4Tiled, Paper::A0] {
        layout(&pieces, paper, &mut ws, &mut out).expect("a layout");
        println!(
            "pattern/sheet: {paper:?}, {} sheets of a grid of {} x {}",
            out.pages.len(),
            out.rows,
            out.cols
        );
    }
    let mut group = c.benchmark_group("pattern");
    group.bench_function("sheet", |b| {
        b.iter(|| {
            let a4 = layout(black_box(&pieces), Paper::A4Tiled, &mut ws, &mut out);
            let n = out.pages.len();
            let a0 = layout(black_box(&pieces), Paper::A0, &mut ws, &mut out);
            black_box((a4, a0, n, out.pages.len()))
        });
    });
    group.finish();
}

/// The fabric of 20 pieces of 400 points (M5-T11): a garment far larger than any
/// reference one, a third on the fold, a third as pairs, two wider than half the fabric.
/// `fabric_strips`: with the strips of a neckline, two armholes and a waist.
fn fabric_need(c: &mut Criterion) {
    use mou_pattern::sheet::{FABRIC_WIDTH_MM, FabricLayout, PrintPiece, fabric_need_either_way};
    use mou_pattern::strips::Strip;
    const POINTS: u32 = 400;
    let cuts: Vec<CutLine> = (0..20_u32)
        .map(|k| {
            let w = if k % 9 == 4 {
                900.0
            } else {
                120.0 + 25.0 * f64::from(k % 7)
            };
            let h = 200.0 + 30.0 * f64::from(k);
            let mut ring: Vec<glam::DVec2> = (0..POINTS)
                .map(|i| {
                    let a = TAU * f64::from(i) / f64::from(POINTS);
                    let waist = 1.0 - 0.15 * (2.0 * a).cos();
                    glam::DVec2::new(w / 2.0 * (1.0 + a.cos() * waist), h / 2.0 * (1.0 + a.sin()))
                })
                .collect();
            ring.push(ring[0]);
            let mut cut = CutLine::new();
            cut.bbox = [glam::DVec2::ZERO, glam::DVec2::new(w, h)];
            cut.points = ring;
            if k % 3 == 0 {
                // The leftmost point is on the fold, upright.
                cut.fold = Some([
                    glam::DVec2::new(0.0, 0.4 * h),
                    glam::DVec2::new(0.0, 0.6 * h),
                ]);
            }
            cut
        })
        .collect();
    let outline = PatternPiece::new();
    let pieces: Vec<PrintPiece<'_>> = cuts
        .iter()
        .enumerate()
        .map(|(k, cut_line)| PrintPiece {
            piece: &outline,
            cut_line,
            notches: &[],
            name: "piece",
            mirrored_pair: k % 3 == 1,
            centre: &[],
            gather: &[],
        })
        .collect();
    let strips =
        [(600.0, true), (480.0, true), (480.0, true), (1000.0, false)].map(|(long_mm, bias)| {
            Strip {
                long_mm,
                wide_mm: if bias { 40.0 } else { 100.0 },
                bias,
            }
        });
    let mut out = FabricLayout::new();
    let mut count = |strips: &[Strip]| {
        fabric_need_either_way(black_box(&pieces), 0, strips, FABRIC_WIDTH_MM, &mut out)
    };
    let need = count(&strips).expect("it fits");
    println!(
        "pattern/fabric_need: {:.0} mm ({:.0} folded, {:.0} for the strips)",
        need.length_mm, need.folded_mm, need.strips_mm
    );
    let mut group = c.benchmark_group("pattern");
    group.bench_function("fabric_need", |b| {
        b.iter(|| black_box(count(&[])));
    });
    group.bench_function("fabric_strips", |b| {
        b.iter(|| black_box(count(black_box(&strips))));
    });
    group.finish();
}

criterion_group!(
    benches,
    piece_extract,
    dart_slit,
    flatten_5k,
    flatten_5k_fold,
    outline_and_table,
    seam_table,
    band,
    fly,
    rings_of_a_flounce,
    allowance,
    hem,
    hem_fanned,
    sheet,
    fabric_need
);
criterion_main!(benches);
