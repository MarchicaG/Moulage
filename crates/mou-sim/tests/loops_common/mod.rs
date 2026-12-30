//! What the tests of the loops of free border share (M4-T06b): garments made by hand, and
//! the invariants every set of loops must keep, checked against the meshes, the outlines and
//! the pairs without going through `sew::loops` again.

use std::collections::{BTreeMap, BTreeSet};

use glam::DVec2;
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::seams::{Seam, SeamKind, SeamSide};
use mou_sim::color::{ColorOrder, ROUNDS_NONE};
use mou_sim::cpu::{BAND_JUMP, Band};
use mou_sim::mesh::{Diagonals, GRAIN_UP, MeshInput, MeshWorkspace, SimMesh, mesh_piece};
use mou_sim::pack::{
    Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack, pack_taped,
};
use mou_sim::sew::{
    EdgeCounts, LoopClass, Loops, NO_COPY, NO_VERTEX, SewPiece, Sewing, edge_counts, loops, sew,
};

use crate::mesh_common::outline;

/// The lattice of these tests, mm: shapes of their own, not the step of the product.
pub const STEP_MM: f64 = 10.0;

/// The length of a loop against the sum of its segments on the paper, relative (the length
/// is stored as `f32`: 6e-8).
pub const REST_TOL: f64 = 1e-6;

pub fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// A rectangle with its top left corner at `(x, y)`. Stretch 0 is its left side, going down;
/// 1 the bottom, going right; 2 the right side, going up; 3 the top, going left.
pub fn rect(x: f64, y: f64, w: f64, h: f64) -> PatternPiece {
    outline(&[
        vec![p(x, y)],
        vec![p(x, y + h)],
        vec![p(x + w, y + h)],
        vec![p(x + w, y)],
    ])
}

pub const LEFT: u32 = 0;
pub const BOTTOM: u32 = 1;
pub const RIGHT: u32 = 2;
pub const TOP: u32 = 3;
/// The two lips of the dart of [`panel`], and the top on its left.
pub const LIP_IN: u32 = 4;
pub const LIP_OUT: u32 = 5;
pub const TOP_LEFT: u32 = 6;

/// A panel with its top left corner at `(x, 0)`: `w` wide, its left side `l` long and its
/// right side `r` long (the bottom slants). With `dart`, a dart is cut from the middle of its
/// top, closed at the mouth: stretches [`LIP_IN`] and [`LIP_OUT`] are its lips and the top is
/// two stretches, [`TOP`] on the right of the mouth and [`TOP_LEFT`] on its left.
pub fn panel(x: f64, w: f64, l: f64, r: f64, dart: bool) -> PatternPiece {
    let mut stretches = vec![
        vec![p(x, 0.0)],
        vec![p(x, l)],
        vec![p(x + w, r)],
        vec![p(x + w, 0.0)],
    ];
    if !dart {
        return outline(&stretches);
    }
    let depth = 0.4 * l.min(r);
    let half = (0.04 * w).min(3.0);
    let (mouth, apex) = (p(x + 0.5 * w, 0.0), p(x + 0.5 * w, depth));
    stretches.push(vec![mouth, p(x + 0.5 * w + half, 0.5 * depth)]);
    stretches.push(vec![apex, p(x + 0.5 * w - half, 0.5 * depth)]);
    stretches.push(vec![mouth]);
    let mut piece = outline(&stretches);
    crate::mesh_common::lips(&mut piece, LIP_IN as usize, LIP_OUT as usize);
    piece
}

/// A seam between stretch `a.1` of piece `a.0` and stretch `b.1` of piece `b.0`, the second
/// running against the first.
pub fn join(a: (u32, u32), b: (u32, u32)) -> Seam {
    seam(SeamKind::Join, a, b, true, false)
}

/// The centre of piece `piece` sewn along stretch `edge` to its mirrored copy.
pub fn twin(piece: u32, edge: u32) -> Seam {
    seam(SeamKind::Join, (piece, edge), (piece, edge), false, true)
}

/// The two lips of the dart of a [`panel`].
pub fn dart(piece: u32) -> Seam {
    seam(
        SeamKind::Dart,
        (piece, LIP_IN),
        (piece, LIP_OUT),
        true,
        false,
    )
}

pub fn seam(kind: SeamKind, a: (u32, u32), b: (u32, u32), reversed: bool, twin: bool) -> Seam {
    Seam {
        arc: 0,
        curve: 0,
        kind,
        sides: [
            SeamSide {
                piece: a.0,
                edge: a.1,
                reversed: false,
                twin: false,
            },
            SeamSide {
                piece: b.0,
                edge: b.1,
                reversed,
                twin,
            },
        ],
        label: 0,
        len_mm: [f64::NAN; 2],
        fullness: [1.0; 2],
        run: 0,
    }
}

/// A piece of a garment made by hand.
#[derive(Default, Clone)]
pub struct Made {
    pub outline: PatternPiece,
    pub centre: Vec<Option<CentreKind>>,
    pub gather: Vec<f64>,
    pub copy: bool,
}

impl Made {
    pub fn new(outline: PatternPiece) -> Self {
        Self {
            outline,
            ..Self::default()
        }
    }

    pub fn copied(mut self) -> Self {
        self.copy = true;
        self
    }

    pub fn centre(mut self, edge: u32, kind: CentreKind) -> Self {
        self.centre.resize(self.outline.edges.len(), None);
        self.centre[edge as usize] = Some(kind);
        self
    }

    pub fn gathered(mut self, edge: u32, ratio: f64) -> Self {
        self.gather.resize(self.outline.edges.len(), 1.0);
        self.gather[edge as usize] = ratio;
        self
    }
}

pub fn inputs(made: &[Made]) -> Vec<SewPiece<'_>> {
    made.iter()
        .map(|m| SewPiece {
            outline: &m.outline,
            centre: &m.centre,
            gather: &m.gather,
            copy: m.copy,
        })
        .collect()
}

/// Meshes, sewing and loops of a garment made by hand.
pub struct Dressed {
    pub meshes: Vec<SimMesh>,
    pub sewing: Sewing,
    pub loops: Loops,
}

pub fn meshes_of(made: &[Made], seams: &[Seam], step_mm: f64) -> Vec<SimMesh> {
    let pieces = inputs(made);
    let mut counts = EdgeCounts::new();
    edge_counts(&pieces, seams, step_mm, &mut counts);
    let mut ws = MeshWorkspace::new();
    pieces
        .iter()
        .enumerate()
        .map(|(i, piece)| {
            let mut mesh = SimMesh::new();
            let input = MeshInput {
                piece: piece.outline,
                counts: counts.of(i),
                centre: piece.centre,
                grain: GRAIN_UP,
                step_mm,
                diagonals: Diagonals::Same,
            };
            mesh_piece(&input, &mut ws, &mut mesh).unwrap_or_else(|e| panic!("piece {i}: {e}"));
            mesh
        })
        .collect()
}

pub fn dress(made: &[Made], seams: &[Seam], step_mm: f64) -> Dressed {
    let pieces = inputs(made);
    let meshes = meshes_of(made, seams, step_mm);
    let mut sewing = Sewing::new();
    sew(&pieces, &meshes, seams, &mut sewing);
    let mut found = Loops::new();
    loops(&pieces, &meshes, &sewing, &mut found);
    Dressed {
        meshes,
        sewing,
        loops: found,
    }
}

/// The meshes of the garment in the order of its vertices: each piece, then its copy.
pub fn worn_meshes(made: &[Made], meshes: &[SimMesh]) -> Vec<SimMesh> {
    let mut worn = Vec::new();
    for (piece, mesh) in made.iter().zip(meshes) {
        worn.push(mesh.clone());
        if piece.copy {
            let mut copy = SimMesh::new();
            mesh.write_mirrored(&mut copy);
            worn.push(copy);
        }
    }
    worn
}

/// The garment hung flat from its top: a vertex at `(x, y)` on the table (y down) is at
/// `(x, −y, 0)` in space. The cloth is under every top stretch and over every bottom one.
#[allow(clippy::cast_possible_truncation)]
pub fn hung(worn: &[SimMesh]) -> Vec<[f32; 3]> {
    worn.iter()
        .flat_map(|mesh| &mesh.rest)
        .map(|q| [q.x as f32, -q.y as f32, 0.0])
        .collect()
}

/// The garment packed where `positions` say, with its tapes or without.
pub fn packed(
    worn: &[SimMesh],
    positions: &[[f32; 3]],
    sewing: &Sewing,
    tapes: Option<&Loops>,
) -> Garment {
    let pieces: Vec<PackPiece<'_>> = worn
        .iter()
        .map(|mesh| PackPiece { mesh, piece: 0 })
        .collect();
    let input = PackInput {
        pieces: &pieces,
        positions: Positions::Xyz(positions),
        metric0: Metric::Paper,
        links: &sewing.links,
        tri_order: ColorOrder::Ascending,
        tri_rounds: ROUNDS_NONE,
    };
    let mut garment = Garment::new();
    let mut ws = PackWorkspace::new();
    match tapes {
        Some(tapes) => pack_taped(&input, tapes, &mut ws, &mut garment),
        None => pack(&input, &mut ws, &mut garment),
    }
    .expect("a garment");
    garment
        .cloth()
        .check(garment.vertex_count(), &mut Vec::new())
        .expect("a cloth the solver takes, tapes and all");
    garment
}

/// What the loops of a garment measure.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Looped {
    /// Free segments of the garment, found without `sew::loops`.
    pub free: usize,
    /// Those on a loop, and the seams the loops cross.
    pub closed: usize,
    pub jumps: usize,
    /// The widest difference between the length of a loop and the sum of its segments on the
    /// paper, relative; and the same for its tape.
    pub rest_off: f64,
}

/// The free segments of the garment, read from the pieces and the meshes: `(a, b)` with
/// `a < b` to its length on the table, mm, and its length over the ratio it is gathered by.
pub fn free_segments(
    pieces: &[SewPiece<'_>],
    meshes: &[SimMesh],
    seams: &[Seam],
    sewing: &Sewing,
) -> BTreeMap<(u32, u32), (f64, f64)> {
    let mut free = BTreeMap::new();
    for (p, piece) in pieces.iter().enumerate() {
        let mesh = &meshes[p];
        for e in 0..piece.outline.edges.len() {
            let sewn = seams.iter().any(|s| {
                s.sides
                    .iter()
                    .any(|side| side.piece as usize == p && side.edge as usize == e)
            });
            if sewn || piece.centre.get(e).copied().flatten().is_some() {
                continue;
            }
            let ratio = piece
                .gather
                .get(e)
                .copied()
                .filter(|r| r.is_finite() && *r > 1.0)
                .unwrap_or(1.0);
            let mut bases = vec![sewing.piece_first[p]];
            if sewing.copy_first[p] != NO_COPY {
                bases.push(sewing.copy_first[p]);
            }
            for base in bases {
                for stretch in [mesh.edge(e), mesh.mirrored_edge(e)] {
                    for w in stretch.windows(2) {
                        let mm = mesh.rest[w[0] as usize].distance(mesh.rest[w[1] as usize]);
                        let (a, b) = (base + w[0], base + w[1]);
                        let twice = free.insert((a.min(b), a.max(b)), (mm, mm / ratio));
                        assert!(twice.is_none(), "segment {a}-{b} twice on the border");
                    }
                }
            }
        }
    }
    free
}

/// Checks the loops of a garment:
///
/// - the loops follow each other in `vertices` without gaps, each of three entries at least,
///   never two jumps in a row, no vertex twice;
/// - every step of a loop that is not a jump is a free segment of the garment, with its
///   length and the third vertex of its triangle; no free segment is on two loops;
/// - a jump goes between two different vertices the pairs sew into one point;
/// - the free segments that are on no loop are as many as `open_edges` says;
/// - `rest0` is the sum of the segments on the paper and `rest1` that of each over its ratio;
///   a loop is a cord if and only if one of its segments is gathered.
// The lengths are compared to the bit: they are the same subtraction of the same numbers.
#[allow(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::float_cmp
)]
pub fn check_loops(
    pieces: &[SewPiece<'_>],
    meshes: &[SimMesh],
    seams: &[Seam],
    sewing: &Sewing,
    found: &Loops,
    what: &str,
) -> Looped {
    let free = free_segments(pieces, meshes, seams, sewing);
    let n = sewing.vertices as usize;

    // The points of the garment: vertices the pairs sew together, directly or not.
    let mut point: Vec<usize> = (0..n).collect();
    let mut changed = true;
    while changed {
        changed = false;
        for link in sewing.pair_links() {
            let low = point[link.a as usize].min(point[link.b as usize]);
            for v in [link.a, link.b] {
                if point[v as usize] != low {
                    point[v as usize] = low;
                    changed = true;
                }
            }
        }
    }

    // The triangles of the garment, to find the cloth side of a segment.
    let mut sides: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
    for (p, mesh) in meshes.iter().enumerate() {
        let mut bases = vec![sewing.piece_first[p]];
        if sewing.copy_first[p] != NO_COPY {
            bases.push(sewing.copy_first[p]);
        }
        for base in bases {
            for tri in &mesh.triangles {
                for k in 0..3 {
                    let (a, b, c) = (
                        tri[k] + base,
                        tri[(k + 1) % 3] + base,
                        tri[(k + 2) % 3] + base,
                    );
                    sides.entry((a.min(b), a.max(b))).or_default().push(c);
                }
            }
        }
    }

    assert_eq!(found.bands.len(), found.class.len(), "{what}: classes");
    assert_eq!(found.bands.len(), found.cosine.len(), "{what}: cosines");
    assert_eq!(found.vertices.len(), found.edge_mm.len(), "{what}: lengths");
    assert_eq!(found.vertices.len(), found.inside.len(), "{what}: insides");
    let mut m = Looped {
        free: free.len(),
        ..Looped::default()
    };
    let mut seen_vertex = BTreeSet::new();
    let mut seen_segment = BTreeSet::new();
    let mut at = 0_usize;
    for (k, band) in found.bands.iter().enumerate() {
        let Band {
            first,
            count,
            rest0,
            rest1,
        } = *band;
        assert_eq!(first as usize, at, "{what}: loop {k} starts");
        at += count as usize;
        assert!(count >= 3, "{what}: loop {k} has {count} entries");
        let ring = found.ring(k);
        assert_eq!(ring.len(), count as usize, "{what}: loop {k}");
        let (mut paper, mut tape) = (0.0_f64, 0.0_f64);
        for (i, &entry) in ring.iter().enumerate() {
            let slot = first as usize + i;
            let next = ring[(i + 1) % ring.len()];
            let (a, b) = (entry & !BAND_JUMP, next & !BAND_JUMP);
            assert!((a as usize) < n, "{what}: loop {k}, vertex {a}");
            assert!(
                seen_vertex.insert(a),
                "{what}: vertex {a} twice in the loops"
            );
            if entry & BAND_JUMP != 0 {
                assert!(
                    next & BAND_JUMP == 0,
                    "{what}: loop {k}, two jumps in a row"
                );
                assert_ne!(a, b, "{what}: loop {k}, a jump to itself");
                assert_eq!(
                    point[a as usize], point[b as usize],
                    "{what}: loop {k} jumps from {a} to {b}, not sewn together"
                );
                assert!(found.edge_mm[slot] == 0.0, "{what}: a jump with a length");
                assert_eq!(
                    found.inside[slot], NO_VERTEX,
                    "{what}: a jump with a triangle"
                );
                m.jumps += 1;
                continue;
            }
            let key = (a.min(b), a.max(b));
            let Some(&(mm, taped)) = free.get(&key) else {
                panic!("{what}: loop {k} steps from {a} to {b}, not a free segment");
            };
            assert!(seen_segment.insert(key), "{what}: segment {a}-{b} twice");
            assert!(found.edge_mm[slot] == mm, "{what}: length of {a}-{b}");
            let thirds = &sides[&key];
            assert_eq!(thirds.len(), 1, "{what}: {a}-{b} is not on the border");
            assert_eq!(
                found.inside[slot], thirds[0],
                "{what}: cloth side of {a}-{b}"
            );
            paper += mm;
            tape += taped;
            m.closed += 1;
        }
        for (stored, sum, name) in [(rest0, paper, "rest0"), (rest1, tape, "rest1")] {
            let off = (f64::from(stored) - sum).abs() / sum;
            assert!(
                off <= REST_TOL,
                "{what}: loop {k}, {name} {stored} against {sum}"
            );
            m.rest_off = m.rest_off.max(off);
        }
        assert_eq!(
            found.class[k] == LoopClass::Cord,
            tape < paper,
            "{what}: loop {k} is {:?}, paper {paper}, tape {tape}",
            found.class[k]
        );
    }
    assert_eq!(at, found.vertices.len(), "{what}: entries of no loop");
    assert_eq!(m.closed, found.closed_edges(), "{what}: closed edges");
    assert_eq!(
        m.closed + found.open_edges as usize,
        m.free,
        "{what}: every free segment on a loop or on a chain that is counted"
    );
    assert_eq!(
        found.open_edges == 0,
        found.open_chains == 0,
        "{what}: chains and their segments"
    );
    m
}

/// The loop that passes through a vertex at `(x, y)` on the table (within 1e-9 mm).
pub fn loop_at(dressed: &Dressed, made: &[Made], at: DVec2) -> Option<usize> {
    let worn = worn_meshes(made, &dressed.meshes);
    let rest: Vec<DVec2> = worn.iter().flat_map(|m| m.rest.iter().copied()).collect();
    (0..dressed.loops.bands.len()).find(|&k| {
        dressed
            .loops
            .ring(k)
            .iter()
            .any(|v| rest[(v & !BAND_JUMP) as usize].distance(at) < 1e-9)
    })
}
