//! Probe M8-T2 (`docs/plans/M8-volant.md` §6 to §8): one cascading flounce made by hand, sewn
//! to a reference garment and let fall in the reference solver on the CPU with the contact
//! of the product (`TouchTuning::GPU`, the lists made again every `TOUCH_REFRESH_GPU`
//! substeps). Nothing of `src/` knows the flounce: it is one more piece given to
//! `mou_sim::pack` with its links. The table is in `docs/plans/M8-volant-note.md`.
//!
//! - `gonna-ruota`: the flounce all round the hem (80 mm deep, fullness 2);
//! - `abito`: the flounce on the lowest 500 mm of the side seam (three layers).
//!
//! The flounce is rings of an annulus: inner radius `r = depth / (fullness − 1)`, each an
//! open sector meshed by `mesh_piece` at the step of the product, the inner border with
//! the segments of the border it is sewn to, the rings sewn to each other along their cuts.
//!
//! ```text
//! CARGO_INCREMENTAL=0 cargo test -p mou-core --release --test flounce_probe -- \
//!     --ignored --nocapture --exact ruota_44
//! ```
//!
//! `FLOUNCE_POSE`: `grow` (rows as long as the line, the metric compressed, D61) or `true`
//! (the rings flat at their true shape, beside the garment). `FLOUNCE_TIE`: `chain` (flounce
//! to one side of the seam) or `three` (flounce to both sides). `FLOUNCE_SHOTS=0`: no images.
//! `FLOUNCE_STEP_MM`: the step of the lattice of the flounce alone (outside the variants of
//! T2: point 3 of what the plan does if the budget is passed).
//!
//! The thresholds P1 to P6 are those of the plan and are not to be tuned.
#![cfg(not(target_arch = "wasm32"))]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names
)]

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use std::collections::HashMap;
use std::f64::consts::TAU;
use std::fmt::Write as _;
use std::time::Instant;

use glam::{DVec2, DVec3, Vec3, Vec4};
use mou_core::Engine;
use mou_core::scene::drape::{
    DRAPE_DIAGONALS, DRAPE_GROW_S, DRAPE_LINK_PASSES, DRAPE_SUBSTEPS, DRAPE_TRI_ORDER,
    DRAPE_TRI_ROUNDS,
};
use mou_pattern::outline::{PatternEdge, PatternPiece};
use mou_pattern::piece::RimKind;
use mou_pattern::seams::SeamKind;
use mou_sim::cpu::{BAND_JUMP, COMPRESSION_SOFT, Fabric, Link, STEP_SECONDS, Settings, State};
use mou_sim::cross::{CrossWork, crossings, weld_classes};
use mou_sim::mesh::{MeshInput, MeshWorkspace, STEP_MM, SimMesh, mesh_piece, segments};
use mou_sim::pack::{
    Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack_taped, pack_touch,
};
use mou_sim::place::{OFFSET_MM, PlaceWorkspace, Placed, place_piece_on};
use mou_sim::sdf::SdfGrid;
use mou_sim::sew::{LoopClass, Loops, Sewing, sew};
use mou_sim::touch::{
    self, EDGE_RINGS, Near, TOUCH_NONE, TOUCH_REFRESH_GPU, TOUCH_SLOTS, TouchTuning, TouchUniforms,
};
use sim_garment::{OnBody, Pieces, garment, skin_field};

const RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");
const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

/// The flounce of the probe (plan §8, T2): depth and fullness, and the length of side seam
/// it is sewn to on the dress, mm.
const DEPTH_MM: f64 = 80.0;
const FULLNESS: f64 = 2.0;
const SEAM_RUN_MM: f64 = 500.0;
/// Plan §3: allowance of a cut and the gap kept between the two cuts of a ring, mm.
const CUT_ALLOWANCE_MM: f64 = 10.0;
const CUT_GAP_MM: f64 = 2.0;
/// Chord of the arcs of the outline given to the mesher, mm.
const ARC_CHORD_MM: f64 = 2.0;
/// Plan §6: the fin on a seam leans this much towards the back, degrees.
const LEAN_DEG: f64 = 30.0;
/// Pose `true`: how far from the garment the flat rings start, mm.
const APART_MM: f64 = 30.0;

/// P2: at rest (D81) within this many seconds.
const REST_WITHIN_S: f32 = 10.0;
const REST_SPEED_MM_S: f32 = 10.0;
const REST_FRAMES: u32 = 30;
/// Stop rule: faster than this after the growth is an explosion, mm/s.
const BLOWN_MM_S: f32 = 5000.0;
/// P3: the attachment at most this open, mm; the seams of the garment at most this worse.
const ATTACH_MAX_MM: f32 = 1.0;
const SEAMS_WORSE_MM: f32 = 0.2;
/// P4: hem and waist moved less than this against the garment without the flounce, mm.
const MOVED_MAX_MM: f32 = 3.0;
/// P5: crests of the outer border per ring, and its length against the cut.
const CRESTS_MIN: usize = 3;
const OUTER_MIN: f64 = 0.98;
/// P5: a swing of the outer border is a crest when it rises and falls by at least this, mm
/// (a third of a step of the lattice: under it, it is the noise of the triangles).
const CREST_MM: f32 = 5.0;
/// P6: the time of a step against the garment without the flounce.
const SLOWER_MAX: f64 = 0.15;
/// A vertex of the dress is "at the waist" when it starts within this of the height the
/// run of side seam with the flounce starts at, mm; see the note for why (P4 on a dress).
const WAIST_BAND_MM: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pose {
    Grow,
    True,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tie {
    Chain,
    Three,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Where {
    Hem,
    SideSeam,
}

/// The line the flounce is sewn to: its points in order, each a vertex of the garment.
struct Host {
    /// Vertex of the garment at each point; on a seam the one of the first side.
    v: Vec<u32>,
    /// On a seam, the vertex of the other side at each point.
    other: Vec<u32>,
    /// Where each point starts and the direction the flounce leaves it along (unit).
    at: Vec<DVec3>,
    dir: Vec<DVec3>,
    /// Length on the paper of the segment from point `i` to the next, mm.
    seg: Vec<f64>,
    closed: bool,
}

/// One ring of the flounce in the garment.
struct Ring {
    first: u32,
    /// Inner and outer border, vertices of the garment, both from the start of the ring.
    inner: Vec<u32>,
    outer: Vec<u32>,
    /// Length of the outer border on the paper, mm.
    outer_mm: f64,
}

/// A garment packed, with or without its flounce.
struct Built {
    garment: Garment,
    weld: Vec<u32>,
    /// Vertices and triangles of the garment proper: the flounce follows.
    own_vertices: usize,
    own_triangles: usize,
    /// Seam pairs of the garment proper, and the links of the attachment.
    seams: Vec<[u32; 2]>,
    attach: Vec<[u32; 2]>,
    hem: Vec<u32>,
    waist: Vec<u32>,
    rings: Vec<Ring>,
    /// Full turns of annulus the flounce is: the length of its line over `2πr`.
    turns: f64,
    said: String,
}

fn pose_asked() -> Pose {
    match std::env::var("FLOUNCE_POSE").as_deref() {
        Ok("true") => Pose::True,
        Ok("grow") | Err(_) => Pose::Grow,
        Ok(other) => panic!("FLOUNCE_POSE={other}: grow or true"),
    }
}

/// The step of the lattice of the flounce alone, mm: that of the product, or `FLOUNCE_STEP_MM`
/// (plan §6, what to do if the budget is passed, point 3: 18 mm). Its inner border keeps the
/// segments of the border it is sewn to.
fn flounce_step() -> f64 {
    std::env::var("FLOUNCE_STEP_MM").map_or(STEP_MM, |said| {
        said.parse().expect("FLOUNCE_STEP_MM: millimetres")
    })
}

fn tie_asked() -> Tie {
    match std::env::var("FLOUNCE_TIE").as_deref() {
        Ok("three") => Tie::Three,
        Ok("chain") | Err(_) => Tie::Chain,
        Ok(other) => panic!("FLOUNCE_TIE={other}: chain or three"),
    }
}

/// An outline from the points of its stretches, as `mou-sim/tests/mesh_common` makes it:
/// every stretch free, on its own arc.
fn outline(stretches: &[Vec<DVec2>]) -> PatternPiece {
    let mut piece = PatternPiece::new();
    for (e, stretch) in stretches.iter().enumerate() {
        let start = piece.points.len();
        piece.points.extend_from_slice(stretch);
        piece.edges.push(PatternEdge {
            arc: e as u32,
            curve: 0,
            kind: RimKind::Free,
            line: start as u32..(start + stretch.len() + 1) as u32,
            len_mm: 0.0,
        });
    }
    let first = piece.points[0];
    piece.points.push(first);
    for e in 0..piece.edges.len() {
        let line = piece.edges[e].line.clone();
        let points = &piece.points[line.start as usize..line.end as usize];
        piece.edges[e].len_mm = points.windows(2).map(|w| w[0].distance(w[1])).sum();
    }
    let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    for &p in &piece.points {
        low = low.min(p);
        high = high.max(p);
    }
    piece.bbox = [low, high];
    piece
}

/// The open sector of an annulus of inner radius `r`, `depth` deep, of angle `angle`, about
/// the origin and the x axis. Stretch 0 the inner arc as the angle grows, 1 the cut at its
/// end going out, 2 the outer arc back, 3 the cut at its start coming in: clockwise in the
/// numbers, which is counter-clockwise on a table with y down.
fn sector(r: f64, depth: f64, angle: f64) -> PatternPiece {
    let polar = |rho: f64, phi: f64| DVec2::new(rho * phi.cos(), rho * phi.sin());
    let arc = |rho: f64, from: f64, to: f64| -> Vec<DVec2> {
        let n = ((rho * (to - from).abs() / ARC_CHORD_MM).ceil() as usize).max(4);
        (0..n)
            .map(|k| polar(rho, from + (to - from) * k as f64 / n as f64))
            .collect()
    };
    let half = 0.5 * angle;
    outline(&[
        arc(r, -half, half),
        vec![polar(r, half)],
        arc(r + depth, half, -half),
        vec![polar(r + depth, -half)],
    ])
}

/// What the garment proper is before it is packed.
struct Sewn {
    meshes: Vec<(SimMesh, u32)>,
    start: Vec<[f32; 3]>,
    metric: Vec<[f32; 3]>,
    /// Per vertex: its place in the cloth, mm, and the mesh it is of.
    fabric: Vec<(DVec2, u32)>,
    triangles: Vec<[u32; 3]>,
    sewing: Sewing,
    border: Loops,
    seam_names: Vec<String>,
}

fn sewn(engine: &Engine, field: &SdfGrid) -> Sewn {
    let pattern = &engine.scene().pattern;
    let pieces = Pieces::of(engine);
    let mut mesh_ws = MeshWorkspace::new();
    let meshes = pieces.meshes(engine, &mut mesh_ws);
    let on_body = OnBody::of(engine, &pieces);
    let sew_pieces = pieces.sewn(engine);
    let mut sewing = Sewing::new();
    sew(&sew_pieces, &meshes, &pattern.seams().seams, &mut sewing);
    assert!(sewing.unsewn.is_empty(), "seams not sewn");

    let mut out = Sewn {
        meshes: Vec::new(),
        start: Vec::new(),
        metric: Vec::new(),
        fabric: Vec::new(),
        triangles: Vec::new(),
        sewing,
        border: Loops::new(),
        seam_names: Vec::new(),
    };
    let mut place_ws = PlaceWorkspace::new();
    let (mut placed, mut copy) = (Placed::new(), Placed::new());
    for (i, mesh) in meshes.iter().enumerate() {
        let input = on_body.input(engine, &pieces, &meshes, i);
        let stats = place_piece_on(&input, field, &mut place_ws, &mut placed)
            .unwrap_or_else(|e| panic!("{:?}: {e}", pieces.ids[i]));
        assert_eq!(
            (stats.flipped, stats.outside, stats.blocked),
            (0, 0, 0),
            "{:?}: a pose turned over, outside its piece or through the skin",
            pieces.ids[i]
        );
        let add = |mesh: SimMesh, placed: &Placed, out: &mut Sewn| {
            let base = out.start.len() as u32;
            let k = out.meshes.len() as u32;
            out.start.extend_from_slice(&placed.positions);
            out.metric.extend_from_slice(&placed.metric0);
            out.fabric.extend(mesh.fabric.iter().map(|&p| (p, k)));
            out.triangles
                .extend(mesh.triangles.iter().map(|t| t.map(|v| base + v)));
            out.meshes.push((mesh, i as u32));
        };
        assert_eq!(out.sewing.piece_first[i] as usize, out.start.len());
        add(mesh.clone(), &placed, &mut out);
        if pieces.copies[i] {
            placed.write_mirrored(&mut copy);
            assert_eq!(out.sewing.copy_first[i] as usize, out.start.len());
            let mut mirrored = SimMesh::new();
            mesh.write_mirrored(&mut mirrored);
            add(mirrored, &copy, &mut out);
        }
    }
    assert_eq!(
        out.start.len(),
        out.sewing.vertices as usize,
        "the vertices"
    );
    let start4: Vec<Vec4> = out
        .start
        .iter()
        .map(|p| Vec3::from_array(*p).extend(0.0))
        .collect();
    out.sewing.set_start(&start4);
    mou_sim::sew::loops(&sew_pieces, &meshes, &out.sewing, &mut out.border);
    out.border.classify(&out.start);
    out.seam_names = pattern
        .seams()
        .seams
        .iter()
        .map(|seam| {
            format!(
                "{:?} {}-{}{}",
                seam.kind,
                seam.sides[0].piece,
                seam.sides[1].piece,
                if seam.sides[1].twin { " twin" } else { "" }
            )
        })
        .collect();
    out
}

fn at(start: &[[f32; 3]], v: u32) -> DVec3 {
    Vec3::from_array(start[v as usize]).as_dvec3()
}

/// The loops of free border by mean height at the start: `(loop, height)`, lowest first.
fn loops_by_height(sewn: &Sewn) -> Vec<(usize, f32)> {
    let mut all: Vec<(usize, f32)> = (0..sewn.border.bands.len())
        .map(|k| {
            let ring = sewn.border.ring(k);
            let sum: f32 = ring
                .iter()
                .map(|v| sewn.start[(v & !BAND_JUMP) as usize][1])
                .sum();
            (k, sum / ring.len() as f32)
        })
        .collect();
    all.sort_by(|a, b| a.1.total_cmp(&b.1));
    all
}

/// The hem of the garment as a host: the lowest loop of free border, walked as the loops
/// walk it. Two vertices a seam sews are one point: the one the next segment starts from.
/// The flounce goes on beyond the border, along the cloth (plan §6, "su un bordo").
fn host_hem(sewn: &Sewn) -> Host {
    let (k, _) = loops_by_height(sewn)[0];
    let ring = sewn.border.ring(k);
    let m = ring.len();
    let mut segs: Vec<[u32; 2]> = Vec::new();
    for i in 0..m {
        if ring[i] & BAND_JUMP == 0 {
            segs.push([ring[i], ring[(i + 1) % m] & !BAND_JUMP]);
        }
    }
    // The third corner of the triangle each side of the border is of.
    let mut third: HashMap<[u32; 2], u32> = HashMap::new();
    for t in &sewn.triangles {
        for c in 0..3 {
            let (a, b) = (t[c], t[(c + 1) % 3]);
            third.insert([a.min(b), a.max(b)], t[(c + 2) % 3]);
        }
    }
    let n = segs.len();
    let out_of = |[a, b]: [u32; 2]| -> DVec3 {
        let c = third[&[a.min(b), a.max(b)]];
        let (pa, pb, pc) = (at(&sewn.start, a), at(&sewn.start, b), at(&sewn.start, c));
        let e = (pb - pa).normalize_or_zero();
        let into = (pc - pa) - e * (pc - pa).dot(e);
        -into.normalize_or_zero()
    };
    let raw: Vec<DVec3> = (0..n)
        .map(|i| (out_of(segs[i]) + out_of(segs[(i + n - 1) % n])).normalize_or_zero())
        .collect();
    // Smoothed over five points, so that the rows do not fan where a seam turns the border.
    let dir = (0..n)
        .map(|i| {
            (0..5)
                .map(|d| raw[(i + n + d - 2) % n])
                .sum::<DVec3>()
                .normalize_or_zero()
        })
        .collect();
    Host {
        v: segs.iter().map(|s| s[0]).collect(),
        other: Vec::new(),
        at: segs.iter().map(|s| at(&sewn.start, s[0])).collect(),
        dir,
        seg: segs
            .iter()
            .map(|&[a, b]| {
                let (fa, fb) = (sewn.fabric[a as usize], sewn.fabric[b as usize]);
                assert_eq!(fa.1, fb.1, "a segment of the border on two meshes");
                fa.0.distance(fb.0)
            })
            .collect(),
        closed: true,
    }
}

/// The lowest [`SEAM_RUN_MM`] of the side seam on the side of positive x as a host: the
/// seam between two pieces with the greatest height that starts farthest to that side. The
/// flounce is a fin on the normal of the skin there, leaning towards the back (−z) by
/// [`LEAN_DEG`] (plan §6, "in una cucitura").
fn host_side_seam(engine: &Engine, sewn: &Sewn, field: &SdfGrid, said: &mut String) -> Host {
    let seams = &engine.scene().pattern.seams().seams;
    let pairs = sewn.sewing.pair_links();
    let mut best: Option<(f64, usize)> = None;
    for (s, seam) in seams.iter().enumerate() {
        if seam.kind != SeamKind::Join || seam.sides[1].twin {
            continue;
        }
        let of: Vec<&Link> = pairs
            .iter()
            .zip(&sewn.sewing.source)
            .filter(|(l, src)| **src == s as u32 && sewn.start[l.a as usize][0] > 0.0)
            .map(|(l, _)| l)
            .collect();
        if of.len() < 4 {
            continue;
        }
        let ys = of.iter().map(|l| f64::from(sewn.start[l.a as usize][1]));
        let (low, high) = ys.fold((f64::MAX, f64::MIN), |(l, h), y| (l.min(y), h.max(y)));
        let x = of
            .iter()
            .map(|l| f64::from(sewn.start[l.a as usize][0]))
            .sum::<f64>()
            / of.len() as f64;
        writeln!(
            said,
            "    seam {s} ({}): {} pairs at x > 0, heights {low:.0} to {high:.0}, mean x {x:.0}",
            sewn.seam_names[s],
            of.len()
        )
        .expect("a string");
        // The side seam: upright and long, and to the side. A long seam that is not to the
        // side (a princess line, the centre back) has a smaller mean x.
        let score = (high - low) + 2.0 * x;
        if best.is_none_or(|(b, _)| score > b) {
            best = Some((score, s));
        }
    }
    let (_, s) = best.expect("a seam between two pieces on the side of positive x");
    let mut of: Vec<[u32; 2]> = pairs
        .iter()
        .zip(&sewn.sewing.source)
        .filter(|(l, src)| **src == s as u32 && sewn.start[l.a as usize][0] > 0.0)
        .map(|(l, _)| [l.a, l.b])
        .collect();
    // From the hem up, by the cloth: the vertices of one side follow each other on a mesh.
    of.sort_by(|p, q| sewn.start[p[0] as usize][1].total_cmp(&sewn.start[q[0] as usize][1]));
    let mesh0 = sewn.fabric[of[0][0] as usize].1;
    of.retain(|p| sewn.fabric[p[0] as usize].1 == mesh0);
    let mut run = vec![of[0]];
    let mut len = 0.0;
    let mut seg = Vec::new();
    for w in of.windows(2) {
        if len >= SEAM_RUN_MM {
            break;
        }
        let d = sewn.fabric[w[0][0] as usize]
            .0
            .distance(sewn.fabric[w[1][0] as usize].0);
        assert!(d < 2.5 * STEP_MM, "the side seam is not one chain: {d} mm");
        seg.push(d);
        len += d;
        run.push(w[1]);
    }
    // From the top down, so that the flounce cascades as it is sewn.
    run.reverse();
    seg.reverse();
    writeln!(
        said,
        "    the flounce is on seam {s} ({}), {} segments, {len:.1} mm, from height {:.0} to {:.0}",
        sewn.seam_names[s],
        seg.len(),
        sewn.start[run[0][0] as usize][1],
        sewn.start[run[run.len() - 1][0] as usize][1],
    )
    .expect("a string");
    let places: Vec<DVec3> = run.iter().map(|p| at(&sewn.start, p[0])).collect();
    let n = places.len();
    let lean = LEAN_DEG.to_radians();
    let dir = (0..n)
        .map(|i| {
            let along = (places[(i + 1).min(n - 1)] - places[i.saturating_sub(1)]).normalize();
            let (_, slope) = field.sample_slope(places[i].as_vec3());
            let mut normal = slope.as_dvec3();
            normal = (normal - along * normal.dot(along)).normalize_or_zero();
            if normal == DVec3::ZERO {
                normal = DVec3::X;
            }
            let back = normal.cross(along);
            let back = if back.z > 0.0 { -back } else { back };
            (normal * lean.cos() + back * lean.sin()).normalize()
        })
        .collect();
    Host {
        v: run.iter().map(|p| p[0]).collect(),
        other: run.iter().map(|p| p[1]).collect(),
        at: places,
        dir,
        seg,
        closed: false,
    }
}

/// The rings of the flounce on `host`, added to `sewn` as more pieces: meshes, where they
/// start, the metric they start from and their links. Returns the rings and the links of
/// the attachment.
fn add_flounce(
    sewn: &mut Sewn,
    links: &mut Vec<Link>,
    host: &Host,
    field: &SdfGrid,
    (pose, tie): (Pose, Tie),
    said: &mut String,
) -> (Vec<Ring>, Vec<[u32; 2]>) {
    let r = DEPTH_MM / (FULLNESS - 1.0);
    let theta_max = TAU - 2.0 * (CUT_ALLOWANCE_MM + CUT_GAP_MM) / r;
    let total: f64 = host.seg.iter().sum();
    let segs = host.seg.len();
    let count = ((total / r / theta_max).ceil() as usize).max(1);
    let points = host.at.len();
    let point = |i: usize| if host.closed { i % points } else { i };
    let piece = sewn.meshes.iter().map(|m| m.1).max().map_or(0, |p| p + 1);
    let mut mesh_ws = MeshWorkspace::new();
    let (mut rings, mut attach) = (Vec::new(), Vec::new());
    let mut cuts: Vec<[Vec<u32>; 2]> = Vec::new();
    let link = |a: u32, b: u32, start: &[[f32; 3]]| Link {
        a,
        b,
        rest0: at(start, a).distance(at(start, b)) as f32,
        rest1: 0.0,
    };
    for ring in 0..count {
        let (from, to) = (ring * segs / count, (ring + 1) * segs / count);
        let len: f64 = host.seg[from..to].iter().sum();
        let angle = len / r;
        assert!(angle <= theta_max + 1e-9, "a ring of {angle} rad");
        let outline = sector(r, DEPTH_MM, angle);
        let step = flounce_step();
        let across = segments(DEPTH_MM, step);
        let counts = [
            (to - from) as u32,
            across,
            segments((r + DEPTH_MM) * angle, step),
            across,
        ];
        let mut mesh = SimMesh::new();
        mesh_piece(
            &MeshInput {
                piece: &outline,
                counts: &counts,
                centre: &[],
                // The grain along the radius at the middle of the sector, towards the
                // border that is sewn (plan §3): the ends of the ring are on the bias.
                grain: DVec2::NEG_X,
                step_mm: step,
                diagonals: DRAPE_DIAGONALS,
            },
            &mut mesh_ws,
            &mut mesh,
        )
        .unwrap_or_else(|e| panic!("ring {ring}: {e}"));
        let base = sewn.start.len() as u32;
        let k = sewn.meshes.len() as u32;
        // Where the ring starts.
        let centre = {
            // Pose `true`: the ring flat, its plane through the chord of its run of host
            // and the direction the flounce leaves along, its cut towards the host.
            let (a, b) = (host.at[point(from)], host.at[point(to)]);
            let mid = host.at[point(usize::midpoint(from, to))];
            let out = host.dir[point(usize::midpoint(from, to))];
            let along = (b - a).normalize_or_zero();
            // On an open line the rings are wider than their runs: each in a plane of
            // its own, [`APART_MM`] from the one before.
            let aside = if host.closed {
                DVec3::ZERO
            } else {
                along.cross(out).normalize_or_zero() * (ring as f64 * APART_MM)
            };
            (mid + out * (r + DEPTH_MM + APART_MM) + aside, along, out)
        };
        for &p in &mesh.rest {
            let (rho, phi) = (p.length(), p.y.atan2(p.x));
            let place = match pose {
                Pose::Grow => {
                    // A row is as long as the line: the vertex at the fraction `f` of the
                    // ring and `d` from its inner border is `d` beyond the point of the
                    // host at the same fraction.
                    let f = ((phi + 0.5 * angle) / angle).clamp(0.0, 1.0);
                    let s = f * (to - from) as f64;
                    let i = (s.floor() as usize).min(to - from - 1);
                    let w = s - i as f64;
                    let (i0, i1) = (point(from + i), point(from + i + 1));
                    let on = host.at[i0].lerp(host.at[i1], w);
                    let dir = host.dir[i0].lerp(host.dir[i1], w).normalize();
                    let d = rho - r;
                    let mut q = on + dir * d;
                    if d > 1e-6 {
                        // Out of the skin by the field, as the pose of the garment is.
                        for _ in 0..4 {
                            let (depth, slope) = field.sample_slope(q.as_vec3());
                            if f64::from(depth) < OFFSET_MM && slope != Vec3::ZERO {
                                q += slope.normalize().as_dvec3() * (OFFSET_MM - f64::from(depth));
                            }
                        }
                    }
                    q
                }
                Pose::True => {
                    let (c, along, out) = centre;
                    // The cut (φ = ±angle/2, at −x for a full ring) towards the host.
                    c + along * (rho * phi.sin()) + out * (rho * phi.cos())
                }
            };
            sewn.start.push(place.as_vec3().to_array());
        }
        sewn.fabric.extend(mesh.fabric.iter().map(|&p| (p, k)));
        for t in &mesh.triangles {
            let [a, b, c] = t.map(|v| v as usize);
            let (e1, e2) = (
                mesh.fabric[b] - mesh.fabric[a],
                mesh.fabric[c] - mesh.fabric[a],
            );
            let p = |v: usize| at(&sewn.start, base + v as u32);
            let (d1, d2) = (p(b) - p(a), p(c) - p(a));
            // `JᵀJ` of the map from the cloth to where the triangle starts (D61), as
            // `place.rs` writes it.
            let det = e1.perp_dot(e2);
            let along_u = (d1 * e2.y - d2 * e1.y) / det;
            let along_v = (d2 * e1.x - d1 * e2.x) / det;
            sewn.metric.push(match pose {
                Pose::Grow => [
                    along_u.length_squared() as f32,
                    along_u.dot(along_v) as f32,
                    along_v.length_squared() as f32,
                ],
                Pose::True => [1.0, 0.0, 1.0],
            });
            sewn.triangles.push(t.map(|v| base + v));
        }
        let edge = |e: usize| -> Vec<u32> { mesh.edge(e).iter().map(|v| base + v).collect() };
        let inner = edge(0);
        let mut outer = edge(2);
        outer.reverse();
        assert_eq!(
            inner.len(),
            to - from + 1,
            "the inner border of ring {ring}"
        );
        for (j, &v) in inner.iter().enumerate() {
            let i = point(from + j);
            links.push(link(v, host.v[i], &sewn.start));
            attach.push([v, host.v[i]]);
            if tie == Tie::Three && !host.other.is_empty() {
                links.push(link(v, host.other[i], &sewn.start));
                attach.push([v, host.other[i]]);
            }
        }
        let mut start_cut = edge(3);
        start_cut.reverse();
        cuts.push([start_cut, edge(1)]);
        let outer_mm = outer
            .windows(2)
            .map(|w| {
                sewn.fabric[w[0] as usize]
                    .0
                    .distance(sewn.fabric[w[1] as usize].0)
            })
            .sum();
        rings.push(Ring {
            first: base,
            inner,
            outer,
            outer_mm,
        });
        writeln!(
            said,
            "    ring {ring}: {angle:.3} rad, {} vertices, {} triangles, inner {} segments, \
             outer {} segments of {outer_mm:.0} mm",
            mesh.rest.len(),
            mesh.triangles.len(),
            counts[0],
            counts[2],
        )
        .expect("a string");
        sewn.meshes.push((mesh, piece));
    }
    // The rings sewn to each other along their cuts: the end of one to the start of the
    // next, inner end to inner end.
    for ring in 0..count {
        let next = (ring + 1) % count;
        if next == 0 && !host.closed {
            continue;
        }
        let (a, b) = (&cuts[ring][1], &cuts[next][0]);
        assert_eq!(a.len(), b.len(), "the two sides of a cut");
        for (&va, &vb) in a.iter().zip(b) {
            links.push(link(va, vb, &sewn.start));
        }
    }
    (rings, attach)
}

/// The garment of `json` at `size`, with the flounce at `flounce` or without.
fn build(engine: &Engine, field: &SdfGrid, place: Where, flounce: Option<(Pose, Tie)>) -> Built {
    let mut sewn = sewn(engine, field);
    let mut said = String::new();
    let (own_vertices, own_triangles) = (sewn.start.len(), sewn.triangles.len());
    let seams: Vec<[u32; 2]> = sewn
        .sewing
        .pair_links()
        .iter()
        .map(|l| [l.a, l.b])
        .collect();
    let by_height = loops_by_height(&sewn);
    let ring_of =
        |k: usize| -> Vec<u32> { sewn.border.ring(k).iter().map(|v| v & !BAND_JUMP).collect() };
    let hem = ring_of(by_height[0].0);
    for &(k, y) in &by_height {
        writeln!(
            said,
            "    loop {k}: {:?}, {} vertices, mean height {y:.0}, {:.0} mm on the paper",
            sewn.border.class[k],
            sewn.border.ring(k).len(),
            sewn.border.bands[k].rest0,
        )
        .expect("a string");
    }
    let host = match place {
        Where::Hem => host_hem(&sewn),
        Where::SideSeam => host_side_seam(engine, &sewn, field, &mut said),
    };
    // The waist: on a skirt the loop it hangs from; on a dress the vertices that start at
    // the height the run of seam with the flounce starts at (its upper end).
    let waist: Vec<u32> = match place {
        Where::Hem => by_height
            .iter()
            .rev()
            .find(|(k, _)| sewn.border.class[*k] == LoopClass::High)
            .map(|&(k, _)| ring_of(k))
            .expect("a waist"),
        Where::SideSeam => {
            let top = host.at[0].y as f32;
            (0..own_vertices as u32)
                .filter(|&v| (sewn.start[v as usize][1] - top).abs() < WAIST_BAND_MM)
                .collect()
        }
    };
    let mut links = sewn.sewing.links.clone();
    let (rings, attach) = match flounce {
        Some(how) => add_flounce(&mut sewn, &mut links, &host, field, how, &mut said),
        None => (Vec::new(), Vec::new()),
    };
    let pack_pieces: Vec<PackPiece<'_>> = sewn
        .meshes
        .iter()
        .map(|(mesh, piece)| PackPiece {
            mesh,
            piece: *piece,
        })
        .collect();
    let mut garment = Garment::new();
    let mut ws = PackWorkspace::new();
    pack_taped(
        &PackInput {
            pieces: &pack_pieces,
            positions: Positions::Xyz(&sewn.start),
            metric0: Metric::F32(&sewn.metric),
            links: &links,
            tri_order: DRAPE_TRI_ORDER,
            tri_rounds: DRAPE_TRI_ROUNDS,
        },
        &sewn.border,
        &mut ws,
        &mut garment,
    )
    .expect("a garment with its flounce");
    garment
        .cloth()
        .check(garment.vertex_count(), &mut Vec::new())
        .expect("a cloth");
    pack_touch(&mut ws, &mut garment).expect("the lists of the contact");
    let mut weld = Vec::new();
    weld_classes(garment.vertex_count(), &garment.links, &mut weld);
    Built {
        garment,
        weld,
        own_vertices,
        own_triangles,
        seams,
        attach,
        hem,
        waist,
        rings,
        turns: host.seg.iter().sum::<f64>() / (TAU * DEPTH_MM / (FULLNESS - 1.0)),
        said,
    }
}

/// What a fall measures.
struct Fall {
    pose_crossed: u32,
    rest_frame: Option<u32>,
    frames: u32,
    nan: bool,
    /// The fastest vertex after the growth, mm/s, and at the last step.
    top_after: f32,
    top_end: f32,
    crossed_end: u32,
    crossed_most: u32,
    seams_max: f32,
    attach_max: f32,
    pos: Vec<Vec3>,
    /// Entries of the rows of the vertices: the most in a row over the fall, the most rows
    /// full at once, and at the end the most and the 99th percentile; the same of the edges.
    row_most: usize,
    rows_full: usize,
    row_end: (usize, usize),
    edge_most: usize,
    edges_crowded: u32,
    ms_per_step: f64,
    tops: Vec<f32>,
}

fn positions4(state: &State) -> Vec<[f32; 4]> {
    state.pos.iter().map(Vec4::to_array).collect()
}

fn fall(built: &Built, field: &SdfGrid) -> Fall {
    let garment = &built.garment;
    let cloth = garment.cloth();
    let n = garment.vertex_count();
    let mut state = garment.state();
    let mut near = Near::new(n);
    near.watch_edges(&cloth, &built.weld, EDGE_RINGS);
    let mut work = CrossWork::new();
    let crossed = |state: &State, work: &mut CrossWork| {
        crossings(&positions4(state), &garment.indices, &built.weld, work).pairs
    };
    let mut out = Fall {
        pose_crossed: crossed(&state, &mut work),
        rest_frame: None,
        frames: 0,
        nan: false,
        top_after: 0.0,
        top_end: 0.0,
        crossed_end: 0,
        crossed_most: 0,
        seams_max: 0.0,
        attach_max: 0.0,
        pos: Vec::new(),
        row_most: 0,
        rows_full: 0,
        row_end: (0, 0),
        edge_most: 0,
        edges_crowded: 0,
        ms_per_step: 0.0,
        tops: Vec::new(),
    };
    let entries = |row: &[u32]| row.iter().filter(|&&e| e != TOUCH_NONE).count();
    let mut contact = touch::Contact {
        near: &mut near,
        skip: garment.touch_skip(),
        uniforms: TouchUniforms::new(&Fabric::TELA, &cloth),
        refresh: TOUCH_REFRESH_GPU,
        tuning: TouchTuning::GPU,
    };
    let last = (REST_WITHIN_S / STEP_SECONDS).round() as u32;
    let started = Instant::now();
    let mut quiet = 0;
    for frame in 1..=last {
        let grown = (frame as f32 * STEP_SECONDS / DRAPE_GROW_S).min(1.0);
        let settings = Settings {
            substeps: DRAPE_SUBSTEPS,
            growth: grown,
            ramp: grown,
            compression: COMPRESSION_SOFT,
            // As the product: a garment with a flounce is left to the soft thread.
            buckle: !garment.has_flounce(),
            ..Settings::default()
        };
        touch::step(
            &mut state,
            &cloth,
            &Fabric::TELA,
            &settings,
            field,
            &mut contact,
        );
        out.frames = frame;
        if !state.is_finite() {
            out.nan = true;
            break;
        }
        let top = state
            .vel
            .iter()
            .map(|v| v.truncate().length())
            .fold(0.0, f32::max);
        out.top_end = top;
        if frame % 30 == 0 {
            out.tops.push(top);
        }
        let (mut most, mut full) = (0, 0);
        for row in contact.near.rows().chunks(TOUCH_SLOTS) {
            let k = entries(row);
            most = most.max(k);
            full += usize::from(k == TOUCH_SLOTS);
        }
        out.row_most = out.row_most.max(most);
        out.rows_full = out.rows_full.max(full);
        if frame % 15 == 0 {
            for e in 0..contact.near.edges() {
                out.edge_most = out.edge_most.max(entries(contact.near.edge_row(e)));
            }
            out.edges_crowded = out.edges_crowded.max(contact.near.edges_left_out().0);
            out.crossed_most = out.crossed_most.max(crossed(&state, &mut work));
        }
        if grown >= 1.0 {
            out.top_after = out.top_after.max(top);
            quiet = if top < REST_SPEED_MM_S { quiet + 1 } else { 0 };
            if quiet == REST_FRAMES {
                out.rest_frame = Some(frame);
                break;
            }
        }
    }
    out.ms_per_step = started.elapsed().as_secs_f64() * 1000.0 / f64::from(out.frames.max(1));
    if out.nan {
        return out;
    }
    out.crossed_end = crossed(&state, &mut work);
    out.crossed_most = out.crossed_most.max(out.crossed_end);
    out.pos = state.pos.iter().map(|p| p.truncate()).collect();
    let apart = |pairs: &[[u32; 2]]| {
        pairs
            .iter()
            .map(|&[a, b]| out.pos[a as usize].distance(out.pos[b as usize]))
            .fold(0.0, f32::max)
    };
    out.seams_max = apart(&built.seams);
    out.attach_max = apart(&built.attach);
    let mut counts: Vec<usize> = contact
        .near
        .rows()
        .chunks(TOUCH_SLOTS)
        .map(entries)
        .collect();
    counts.sort_unstable();
    out.row_end = (counts[counts.len() - 1], counts[counts.len() * 99 / 100]);
    out
}

/// How the outer border of `ring` swings, point by point, and its length against the paper.
///
/// With `q` the point of the inner border at the same fraction as the point `p` of the
/// outer one, `h = p − q` is how the flounce hangs there. `t` is the direction of the inner
/// border, `g` the mean over the ring of the part of `h` square to `t`, and `m = t × g`
/// the direction the border swings along as it waves: the signal is `h · m`, mm.
fn swing(ring: &Ring, pos: &[Vec3]) -> (Vec<f32>, f64) {
    let inner: Vec<Vec3> = ring.inner.iter().map(|&v| pos[v as usize]).collect();
    let outer: Vec<Vec3> = ring.outer.iter().map(|&v| pos[v as usize]).collect();
    let (ni, no) = (inner.len() - 1, outer.len() - 1);
    let frame: Vec<(Vec3, Vec3)> = (0..=no)
        .map(|j| {
            let s = j as f32 / no as f32 * ni as f32;
            let i = (s.floor() as usize).min(ni - 1);
            let q = inner[i].lerp(inner[i + 1], s - i as f32);
            let t = (inner[(i + 3).min(ni)] - inner[i.saturating_sub(2)]).normalize_or_zero();
            (outer[j] - q, t)
        })
        .collect();
    let g: Vec3 = frame.iter().map(|&(h, t)| h - t * h.dot(t)).sum();
    let signal = frame
        .iter()
        .map(|&(h, t)| h.dot(t.cross(g).normalize_or_zero()))
        .collect();
    let len: f64 = outer
        .windows(2)
        .map(|w| f64::from(w[0].distance(w[1])))
        .sum();
    (signal, len / ring.outer_mm)
}

/// Crests of `signal`: maxima by hysteresis, one counted when the signal has fallen
/// [`CREST_MM`] under a maximum that was [`CREST_MM`] over the minimum before it. `laps` 2
/// reads a closed border twice round and counts the second lap, so that a crest across
/// the place the signal starts at is counted once.
fn crests(signal: &[f32], laps: usize) -> usize {
    let (mut count, mut low, mut high, mut rising) = (0, signal[0], signal[0], false);
    for lap in 0..laps {
        for &s in signal {
            if rising {
                high = high.max(s);
                if s < high - CREST_MM {
                    count += usize::from(lap + 1 == laps);
                    rising = false;
                    low = s;
                }
            } else {
                low = low.min(s);
                if s > low + CREST_MM {
                    rising = true;
                    high = s;
                }
            }
        }
    }
    count
}

/// A view of the garment as pixels: orthographic, a depth buffer, each triangle lit from
/// the eye on both faces. `right` and `up` span the image, mm; the eye looks against
/// `right × up`.
struct View {
    name: &'static str,
    right: Vec3,
    up: Vec3,
}

/// What a view shows: positions, triangles and a colour.
type Layer<'a> = (&'a [Vec3], &'a [[u32; 3]], [f32; 3]);

const SHOT_PX_PER_MM: f32 = 1.2;
const SHOT_MARGIN_MM: f32 = 60.0;

fn shoot(path: &str, view: &View, layers: &[Layer<'_>], frame_of: &[Vec3]) {
    let towards = view.right.cross(view.up).normalize();
    let flat = |p: Vec3| (p.dot(view.right), p.dot(view.up), p.dot(towards));
    let (mut low, mut high) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    for &p in frame_of {
        let (x, y, _) = flat(p);
        low = (low.0.min(x), low.1.min(y));
        high = (high.0.max(x), high.1.max(y));
    }
    low = (low.0 - SHOT_MARGIN_MM, low.1 - SHOT_MARGIN_MM);
    high = (high.0 + SHOT_MARGIN_MM, high.1 + SHOT_MARGIN_MM);
    let w = ((high.0 - low.0) * SHOT_PX_PER_MM) as usize;
    let h = ((high.1 - low.1) * SHOT_PX_PER_MM) as usize;
    let mut depth = vec![f32::MIN; w * h];
    let mut rgb = vec![[245_u8; 3]; w * h];
    let light = (towards + 0.5 * view.up + 0.35 * view.right).normalize();
    for (pos, tris, colour) in layers {
        for t in *tris {
            let [a, b, c] = t.map(|v| pos[v as usize]);
            let normal = (b - a).cross(c - a).normalize_or_zero();
            let shade = 0.3 + 0.7 * normal.dot(light).abs();
            let px = |p: Vec3| {
                let (x, y, z) = flat(p);
                (
                    (x - low.0) * SHOT_PX_PER_MM,
                    (high.1 - y) * SHOT_PX_PER_MM,
                    z,
                )
            };
            let (pa, pb, pc) = (px(a), px(b), px(c));
            let area = (pb.0 - pa.0) * (pc.1 - pa.1) - (pb.1 - pa.1) * (pc.0 - pa.0);
            if area.abs() < 1e-6 {
                continue;
            }
            let x0 = pa.0.min(pb.0).min(pc.0).floor().max(0.0) as usize;
            let x1 = (pa.0.max(pb.0).max(pc.0).ceil() as usize).min(w.saturating_sub(1));
            let y0 = pa.1.min(pb.1).min(pc.1).floor().max(0.0) as usize;
            let y1 = (pa.1.max(pb.1).max(pc.1).ceil() as usize).min(h.saturating_sub(1));
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                    let wa = ((pb.0 - fx) * (pc.1 - fy) - (pb.1 - fy) * (pc.0 - fx)) / area;
                    let wb = ((pc.0 - fx) * (pa.1 - fy) - (pc.1 - fy) * (pa.0 - fx)) / area;
                    let wc = 1.0 - wa - wb;
                    if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                        continue;
                    }
                    let z = wa * pa.2 + wb * pb.2 + wc * pc.2;
                    if z > depth[y * w + x] {
                        depth[y * w + x] = z;
                        rgb[y * w + x] = colour.map(|c| (255.0 * c * shade) as u8);
                    }
                }
            }
        }
    }
    // A 24-bit BMP, rows from the bottom, each padded to four bytes.
    let row = (3 * w).div_ceil(4) * 4;
    let mut file = Vec::with_capacity(54 + row * h);
    file.extend_from_slice(b"BM");
    file.extend_from_slice(&((54 + row * h) as u32).to_le_bytes());
    file.extend_from_slice(&[0; 4]);
    file.extend_from_slice(&54_u32.to_le_bytes());
    file.extend_from_slice(&40_u32.to_le_bytes());
    file.extend_from_slice(&(w as i32).to_le_bytes());
    file.extend_from_slice(&(h as i32).to_le_bytes());
    file.extend_from_slice(&1_u16.to_le_bytes());
    file.extend_from_slice(&24_u16.to_le_bytes());
    file.extend_from_slice(&[0; 24]);
    for y in (0..h).rev() {
        for x in 0..w {
            let [r, g, b] = rgb[y * w + x];
            file.extend_from_slice(&[b, g, r]);
        }
        file.resize(file.len() + row - 3 * w, 0);
    }
    std::fs::write(path, file).unwrap_or_else(|e| panic!("{path}: {e}"));
    println!("    image {path} ({}, {w}x{h})", view.name);
}

fn verdict(ok: bool) -> &'static str {
    if ok { "ok" } else { "FAILS" }
}

fn probe(name: &str, json: &str, size: u32, place: Where) {
    let (pose, tie) = (pose_asked(), tie_asked());
    let engine = garment(json, size);
    let field = skin_field(&engine);
    let bare = build(&engine, &field, place, None);
    let with = build(&engine, &field, place, Some((pose, tie)));
    let coarse = if (flounce_step() - STEP_MM).abs() > f64::EPSILON {
        format!(" step {}", flounce_step())
    } else {
        String::new()
    };
    let what = format!("{name} {size} {pose:?} {tie:?}{coarse}");
    println!("{what}\n{}", with.said);
    let colours = |g: &Garment| {
        (
            g.tri_colors.len().saturating_sub(1),
            g.link_colors.len().saturating_sub(1),
        )
    };
    let (n0, n1) = (bare.garment.vertex_count(), with.garment.vertex_count());
    let (t0, t1) = (bare.garment.triangle_count(), with.garment.triangle_count());
    assert_eq!((n0, t0), (with.own_vertices, with.own_triangles));
    let (c0, c1) = (colours(&bare.garment), colours(&with.garment));
    // Dispatches of a substep as `gpu::solver::Plan` counts them, less what is the same in
    // both: one per colour of the triangles, one per colour of the links and pass of them.
    let dispatches = |c: (usize, usize)| c.0 + c.1 * DRAPE_LINK_PASSES as usize;
    println!(
        "    P6 size: vertices {n0} -> {n1} (+{}), triangles {t0} -> {t1} (+{}), links {} -> {}, \
         hinges {} -> {}, colours of triangles {} -> {}, of links {} -> {}, dispatches of the \
         colours in a substep {} -> {}",
        n1 - n0,
        t1 - t0,
        bare.garment.links.len(),
        with.garment.links.len(),
        bare.garment.hinges.len(),
        with.garment.hinges.len(),
        c0.0,
        c1.0,
        c0.1,
        c1.1,
        dispatches(c0),
        dispatches(c1),
    );
    // The two falls side by side, so that the clock of one is the clock of the other.
    let (f0, f1) = std::thread::scope(|scope| {
        let a = scope.spawn(|| fall(&bare, &field));
        let b = scope.spawn(|| fall(&with, &field));
        (
            a.join().expect("the fall without"),
            b.join().expect("the fall with"),
        )
    });
    let said = |f: &Fall| {
        format!(
            "pose crossed {}, rest {}, {} steps, top after the growth {:.0} mm/s, at the end \
             {:.1} mm/s, crossed at the end {} (most {}), seams {:.3} mm, rows most {} (full at \
             once {}), at the end most {} and 99th {}, rows of edges most {} (crowded {}), \
             {:.0} ms a step{}\n      tops every 0.5 s: {:?}",
            f.pose_crossed,
            f.rest_frame.map_or_else(
                || "never".to_owned(),
                |k| format!("at {:.2} s", k as f32 / 60.0)
            ),
            f.frames,
            f.top_after,
            f.top_end,
            f.crossed_end,
            f.crossed_most,
            f.seams_max,
            f.row_most,
            f.rows_full,
            f.row_end.0,
            f.row_end.1,
            f.edge_most,
            f.edges_crowded,
            f.ms_per_step,
            if f.nan { ", NOT A NUMBER" } else { "" },
            f.tops.iter().map(|t| t.round()).collect::<Vec<_>>(),
        )
    };
    println!("    without: {}", said(&f0));
    println!("    with:    {}", said(&f1));

    let p1 = f1.pose_crossed == 0;
    let blown = f1.nan || f1.top_after > BLOWN_MM_S;
    let p2 = !f1.nan && f1.rest_frame.is_some() && f1.crossed_end == 0;
    let mut row = format!(
        "ROW {what} | P1 {} ({} crossed in the pose) | P2 {} (rest {}, crossed at rest {}{})",
        verdict(p1),
        f1.pose_crossed,
        verdict(p2),
        f1.rest_frame.map_or_else(
            || format!("never, {:.0} mm/s at 10 s", f1.top_end),
            |k| { format!("{:.2} s", k as f32 / 60.0) }
        ),
        f1.crossed_end,
        if blown { ", BLOWN" } else { "" },
    );
    if f0.nan || f1.nan {
        println!("{row}");
        return;
    }
    let p3 = f1.attach_max <= ATTACH_MAX_MM && f1.seams_max <= f0.seams_max + SEAMS_WORSE_MM;
    write!(
        row,
        " | P3 {} (attachment {:.3} mm, seams {:.3} against {:.3})",
        verdict(p3),
        f1.attach_max,
        f1.seams_max,
        f0.seams_max
    )
    .expect("a string");
    // P4: the mean height of hem and waist, with against without; the farthest vertex and
    // the mean move are printed beside, not judged (folds that fall elsewhere move far).
    let moved = |set: &[u32]| {
        let mean =
            |f: &Fall| set.iter().map(|&v| f.pos[v as usize].y).sum::<f32>() / set.len() as f32;
        let each = set
            .iter()
            .map(|&v| f1.pos[v as usize].distance(f0.pos[v as usize]));
        (
            mean(&f1) - mean(&f0),
            each.clone().fold(0.0, f32::max),
            each.sum::<f32>() / set.len() as f32,
        )
    };
    let (hem, waist) = (moved(&with.hem), moved(&with.waist));
    let p4 = hem.0.abs() < MOVED_MAX_MM && waist.0.abs() < MOVED_MAX_MM;
    write!(
        row,
        " | P4 {} (hem {:+.2} mm in height, farthest {:.1}, mean move {:.1}; waist {:+.2}, \
         farthest {:.1}, mean move {:.1})",
        verdict(p4),
        hem.0,
        hem.1,
        hem.2,
        waist.0,
        waist.1,
        waist.2
    )
    .expect("a string");
    let swings: Vec<(Vec<f32>, f64)> = with.rings.iter().map(|r| swing(r, &f1.pos)).collect();
    let waves: Vec<(usize, f64)> = swings.iter().map(|(s, len)| (crests(s, 1), *len)).collect();
    let p5 = waves
        .iter()
        .all(|&(c, len)| c >= CRESTS_MIN && len >= OUTER_MIN);
    // Beside the verdict, not in it: the crests of the whole border read as one line (a
    // crest across the cut between two rings is in neither ring alone), and how many
    // that is for a full turn of the annulus (the rings of a short line are not a turn).
    let whole: Vec<f32> = swings.iter().flat_map(|(s, _)| s.iter().copied()).collect();
    let all = crests(&whole, if place == Where::Hem { 2 } else { 1 });
    let turns = with.turns;
    write!(
        row,
        " | P5 {} (crests per ring {:?}, outer border {:?} of the cut; the whole border {all} \
         crests on {turns:.2} turns of annulus, {:.1} a turn)",
        verdict(p5),
        waves.iter().map(|w| w.0).collect::<Vec<_>>(),
        waves
            .iter()
            .map(|w| (w.1 * 1000.0).round() / 1000.0)
            .collect::<Vec<_>>(),
        all as f64 / turns,
    )
    .expect("a string");
    let slower = f1.ms_per_step / f0.ms_per_step - 1.0;
    let larger = n1 as f64 / n0 as f64 - 1.0;
    let p6 = slower <= SLOWER_MAX;
    write!(
        row,
        " | P6 {} (+{:.0}% vertices, {:+.0}% time a step on the CPU over {} and {} steps, rows \
         most {} against {}, 99th {} against {}, full {} against {})",
        verdict(p6),
        100.0 * larger,
        100.0 * slower,
        f1.frames,
        f0.frames,
        f1.row_most,
        f0.row_most,
        f1.row_end.1,
        f0.row_end.1,
        f1.rows_full,
        f0.rows_full,
    )
    .expect("a string");
    println!("{row}");

    if std::env::var("FLOUNCE_SHOTS").as_deref() == Ok("0") {
        return;
    }
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../out/prove/M8-volant/sonda"
    );
    std::fs::create_dir_all(dir).expect("the folder of the images");
    let body = &engine.scene().body;
    let skin: Vec<Vec3> = body.skin_positions().iter().map(|&p| p.into()).collect();
    let skin_tris = body.topology().triangles();
    let first = with.rings.first().map_or(n1, |r| r.first as usize);
    let tris: Vec<[u32; 3]> = with
        .garment
        .indices
        .chunks(3)
        .map(|t| [t[0], t[1], t[2]])
        .collect();
    let (own, flounce): (Vec<[u32; 3]>, Vec<[u32; 3]>) =
        tris.iter().partition(|t| (t[0] as usize) < first);
    let layers: [Layer<'_>; 3] = [
        (&skin, skin_tris, [0.80, 0.72, 0.66]),
        (&f1.pos, &own, [0.55, 0.66, 0.85]),
        (&f1.pos, &flounce, [0.95, 0.55, 0.35]),
    ];
    let turn = |deg: f32, tilt: f32| {
        let (s, c) = deg.to_radians().sin_cos();
        let right = Vec3::new(c, 0.0, -s);
        let (ts, tc) = tilt.to_radians().sin_cos();
        let towards = Vec3::new(s, 0.0, c);
        (right, Vec3::Y * tc - towards * ts)
    };
    let tag = format!("{name}-{size}-{pose:?}-{tie:?}{}", coarse.replace(' ', "-")).to_lowercase();
    for (view, deg, tilt) in [
        ("front", 0.0, 0.0),
        ("side", 90.0, 0.0),
        ("quarter", 50.0, 20.0),
        ("under", 50.0, -30.0),
    ] {
        let (right, up) = turn(deg, tilt);
        shoot(
            &format!("{dir}/{tag}-{view}.bmp"),
            &View {
                name: view,
                right,
                up,
            },
            &layers,
            &f1.pos,
        );
    }
    // The flounce alone from near, where it is: its box only.
    let near: Vec<Vec3> = f1.pos[first..].to_vec();
    let (right, up) = turn(if place == Where::Hem { 0.0 } else { 90.0 }, 10.0);
    shoot(
        &format!("{dir}/{tag}-near.bmp"),
        &View {
            name: "near",
            right,
            up,
        },
        &layers,
        &near,
    );
}

#[test]
#[ignore = "probe M8-T2: minutes on the CPU"]
fn ruota_38() {
    probe("gonna-ruota", RUOTA, 38, Where::Hem);
}

#[test]
#[ignore = "probe M8-T2: minutes on the CPU"]
fn ruota_44() {
    probe("gonna-ruota", RUOTA, 44, Where::Hem);
}

#[test]
#[ignore = "probe M8-T2: minutes on the CPU"]
fn ruota_54() {
    probe("gonna-ruota", RUOTA, 54, Where::Hem);
}

#[test]
#[ignore = "probe M8-T2: minutes on the CPU"]
fn abito_38() {
    probe("abito", ABITO, 38, Where::SideSeam);
}

#[test]
#[ignore = "probe M8-T2: minutes on the CPU"]
fn abito_44() {
    probe("abito", ABITO, 44, Where::SideSeam);
}

#[test]
#[ignore = "probe M8-T2: minutes on the CPU"]
fn abito_54() {
    probe("abito", ABITO, 54, Where::SideSeam);
}
