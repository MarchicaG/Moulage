//! Seam pairs and cords (M4-T02, D63): the counts of the borders, the pairs of every kind of
//! seam, the cords, on garments made by hand. The invariants are those of
//! `sew_common::check_sewing`; here each case adds what is known of it: how many pairs, which
//! vertices, where they are.
//!
//! The garments of `tests/golden/` are in `crates/mou-core/tests/sim_mesh_golden.rs`.

#[allow(dead_code)]
mod mesh_common;
#[allow(dead_code)]
mod sew_common;

use glam::{DVec2, Vec4};
use mesh_common::outline;
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::seams::{Seam, SeamKind, SeamSide};
use mou_sim::mesh::{Diagonals, GRAIN_UP, MeshInput, MeshWorkspace, SimMesh, mesh_piece, segments};
use mou_sim::sew::{CORD, EdgeCounts, NO_COPY, OPEN, SewPiece, Sewing, edge_counts, sew};
use proptest::prelude::*;
use sew_common::{Sewn, bytes, check_sewing, garment_rest};

/// The lattice these tests were written for, mm: they test the mesher on shapes of
/// their own, not the step of the product (`mou_sim::mesh::STEP_MM`, 15 mm since D77).
const STEP_MM: f64 = 10.0;

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// A rectangle with its top left corner at `(x, y)`. Stretch 0 is its left side, going down;
/// 1 the bottom, going right; 2 the right side, going up; 3 the top, going left.
fn rect(x: f64, y: f64, w: f64, h: f64) -> PatternPiece {
    outline(&[
        vec![p(x, y)],
        vec![p(x, y + h)],
        vec![p(x + w, y + h)],
        vec![p(x + w, y)],
    ])
}

const LEFT: u32 = 0;
const BOTTOM: u32 = 1;
const RIGHT: u32 = 2;
const TOP: u32 = 3;

/// A seam between stretch `a.1` of piece `a.0` and stretch `b.1` of piece `b.0`, the second
/// running against the first.
fn join(a: (u32, u32), b: (u32, u32)) -> Seam {
    seam(SeamKind::Join, a, b, true, false)
}

fn seam(kind: SeamKind, a: (u32, u32), b: (u32, u32), reversed: bool, twin: bool) -> Seam {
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
#[derive(Default)]
struct Made {
    outline: PatternPiece,
    centre: Vec<Option<CentreKind>>,
    gather: Vec<f64>,
    copy: bool,
}

impl Made {
    fn new(outline: PatternPiece) -> Self {
        Self {
            outline,
            ..Self::default()
        }
    }

    fn copied(mut self) -> Self {
        self.copy = true;
        self
    }

    fn centre(mut self, edge: u32, kind: CentreKind) -> Self {
        self.centre.resize(self.outline.edges.len(), None);
        self.centre[edge as usize] = Some(kind);
        self
    }

    fn gathered(mut self, edge: u32, ratio: f64) -> Self {
        self.gather.resize(self.outline.edges.len(), 1.0);
        self.gather[edge as usize] = ratio;
        self
    }
}

fn inputs(made: &[Made]) -> Vec<SewPiece<'_>> {
    made.iter()
        .map(|m| SewPiece {
            outline: &m.outline,
            centre: &m.centre,
            gather: &m.gather,
            copy: m.copy,
        })
        .collect()
}

/// Counts, meshes and sewing of a garment.
struct Garment {
    counts: EdgeCounts,
    meshes: Vec<SimMesh>,
    sewing: Sewing,
}

fn make(made: &[Made], seams: &[Seam], step_mm: f64) -> Garment {
    let pieces = inputs(made);
    let mut counts = EdgeCounts::new();
    edge_counts(&pieces, seams, step_mm, &mut counts);
    let mut ws = MeshWorkspace::new();
    let meshes: Vec<SimMesh> = pieces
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
                diagonals: Diagonals::Alternate,
            };
            mesh_piece(&input, &mut ws, &mut mesh).unwrap_or_else(|e| panic!("piece {i}: {e}"));
            mesh
        })
        .collect();
    let mut sewing = Sewing::new();
    sew(&pieces, &meshes, seams, &mut sewing);
    Garment {
        counts,
        meshes,
        sewing,
    }
}

fn checked(made: &[Made], seams: &[Seam], what: &str) -> (Garment, Sewn) {
    let garment = make(made, seams, STEP_MM);
    let sewn = check_sewing(&inputs(made), &garment.meshes, seams, &garment.sewing, what);
    (garment, sewn)
}

/// The widest two vertices sewn together are apart on the table, mm.
fn widest(garment: &Garment) -> f64 {
    let rest = garment_rest(&garment.meshes, &garment.sewing);
    garment
        .sewing
        .pair_links()
        .iter()
        .map(|l| rest[l.a as usize].distance(rest[l.b as usize]))
        .fold(0.0, f64::max)
}

// ---------------------------------------------------------------------------
// Counts
// ---------------------------------------------------------------------------

#[test]
fn a_stretch_on_its_own_is_counted_by_its_length() {
    let made = [Made::new(rect(0.0, 0.0, 304.0, 196.0))];
    let mut counts = EdgeCounts::new();
    edge_counts(&inputs(&made), &[], STEP_MM, &mut counts);
    assert_eq!(counts.of(0), [20, 30, 20, 30]);
    assert_eq!(counts.of(1).len(), 0);
    // A stretch shorter than half a step still has its segment.
    let made = [Made::new(rect(0.0, 0.0, 3.0, 200.0))];
    edge_counts(&inputs(&made), &[], STEP_MM, &mut counts);
    assert_eq!(counts.of(0), [20, 1, 20, 1]);
}

#[test]
fn the_two_sides_of_a_seam_have_the_count_of_the_shorter() {
    // The side of the second piece is 1.6 times that of the first: gathered onto it.
    let made = [
        Made::new(rect(0.0, 0.0, 300.0, 200.0)),
        Made::new(rect(300.0, 0.0, 300.0, 320.0)),
    ];
    let seams = [join((0, RIGHT), (1, LEFT))];
    let mut counts = EdgeCounts::new();
    edge_counts(&inputs(&made), &seams, STEP_MM, &mut counts);
    assert_eq!(counts.of(0)[RIGHT as usize], 20);
    assert_eq!(counts.of(1)[LEFT as usize], 20, "segments of 16 mm");
    // The side that is not sewn keeps its own.
    assert_eq!(counts.of(1)[RIGHT as usize], 32);
    // Whichever side comes first.
    let seams = [join((1, LEFT), (0, RIGHT))];
    edge_counts(&inputs(&made), &seams, STEP_MM, &mut counts);
    assert_eq!(counts.of(1)[LEFT as usize], 20);
    assert_eq!(counts.of(0)[RIGHT as usize], 20);
}

#[test]
fn a_seam_of_pieces_that_are_not_there_changes_nothing() {
    let made = [Made::new(rect(0.0, 0.0, 300.0, 200.0))];
    let mut counts = EdgeCounts::new();
    for seams in [
        [join((0, 9), (0, RIGHT))],
        [join((4, LEFT), (7, RIGHT))],
        [join((0, RIGHT), (u32::MAX, u32::MAX))],
    ] {
        edge_counts(&inputs(&made), &seams, STEP_MM, &mut counts);
        assert_eq!(counts.of(0), [20, 30, 20, 30]);
        let garment = make(&made, &seams, STEP_MM);
        assert_eq!(garment.sewing.unsewn, [0]);
        assert_eq!(garment.sewing.links.len(), 0);
    }
}

// ---------------------------------------------------------------------------
// Pairs
// ---------------------------------------------------------------------------

#[test]
fn two_pieces_are_sewn_vertex_to_vertex() {
    let made = [
        Made::new(rect(0.0, 0.0, 300.0, 200.0)),
        Made::new(rect(300.0, 0.0, 250.0, 200.0)),
    ];
    let seams = [join((0, RIGHT), (1, LEFT))];
    let (garment, sewn) = checked(&made, &seams, "two pieces");
    assert_eq!(sewn.pairs, 21);
    assert_eq!(sewn.cords, 0);
    assert_eq!(sewn.corners, 0);
    // The two sides are the same line of the table: every pair is closed there.
    assert!(widest(&garment) < 1e-9);
    assert_eq!(
        garment.sewing.piece_first,
        [0, small(garment.meshes[0].rest.len())]
    );
    assert_eq!(garment.sewing.copy_first, [NO_COPY; 2]);
    assert!(garment.sewing.source.iter().all(|&s| s == 0));
}

#[test]
fn a_gathered_side_has_the_vertices_of_the_short_one() {
    let made = [
        Made::new(rect(0.0, 0.0, 300.0, 200.0)),
        Made::new(rect(300.0, 0.0, 300.0, 320.0)),
    ];
    let seams = [join((0, RIGHT), (1, LEFT))];
    let (garment, sewn) = checked(&made, &seams, "gathered");
    assert_eq!(sewn.pairs, 21);
    assert!((sewn.longest_mm - 16.0).abs() < 1e-12 && (sewn.shortest_mm - 10.0).abs() < 1e-12);
    // Vertex at `y` of the short side with the vertex at `1.6 y` of the long one.
    let rest = garment_rest(&garment.meshes, &garment.sewing);
    for link in garment.sewing.pair_links() {
        let (a, b) = (rest[link.a as usize], rest[link.b as usize]);
        assert!((b.y - 1.6 * a.y).abs() < 1e-9, "{a} with {b}");
    }
}

#[test]
fn mirrored_pairs_are_sewn_piece_to_piece_and_copy_to_copy() {
    let made = [
        Made::new(rect(100.0, 0.0, 300.0, 200.0)).copied(),
        Made::new(rect(400.0, 0.0, 250.0, 200.0)).copied(),
    ];
    let seams = [join((0, RIGHT), (1, LEFT))];
    let (garment, sewn) = checked(&made, &seams, "mirrored pairs");
    assert_eq!(sewn.pairs, 42);
    let s = &garment.sewing;
    let n = [
        small(garment.meshes[0].rest.len()),
        small(garment.meshes[1].rest.len()),
    ];
    assert_eq!(s.piece_first, [0, 2 * n[0]]);
    assert_eq!(s.copy_first, [n[0], 2 * n[0] + n[1]]);
    assert_eq!(s.vertices, 2 * (n[0] + n[1]));
    // A piece is never sewn to the copy of the other.
    for link in s.pair_links() {
        let copy = [link.a, link.b].map(|v| (n[0]..2 * n[0]).contains(&v) || v >= 2 * n[0] + n[1]);
        assert_eq!(copy[0], copy[1], "{link:?}");
    }
    assert!(widest(&garment) < 1e-9);
}

#[test]
fn a_piece_goes_round_and_is_sewn_to_itself() {
    // A skirt in one piece: its two sides are the two sides of one line.
    let made = [Made::new(rect(0.0, 0.0, 600.0, 400.0))];
    let seams = [join((0, RIGHT), (0, LEFT))];
    let (garment, sewn) = checked(&made, &seams, "round");
    assert_eq!(sewn.pairs, 41);
    // Top with top, bottom with bottom: 600 mm apart on the table, at the same height.
    let rest = garment_rest(&garment.meshes, &garment.sewing);
    for link in garment.sewing.pair_links() {
        let (a, b) = (rest[link.a as usize], rest[link.b as usize]);
        assert!((a.y - b.y).abs() < 1e-9 && ((a.x - b.x).abs() - 600.0).abs() < 1e-9);
    }
}

#[test]
fn the_centre_is_sewn_to_the_mirrored_copy() {
    // The centre back: the left side of the piece, on the centre line of the table, sewn to
    // the same edge of the copy. The two pieces are two meshes; the seam is one edge twice.
    let made = [Made::new(rect(0.0, 0.0, 250.0, 400.0))
        .centre(LEFT, CentreKind::Seam)
        .copied()];
    let seams = [seam(SeamKind::Join, (0, LEFT), (0, LEFT), false, true)];
    let (garment, sewn) = checked(&made, &seams, "twin");
    assert_eq!(sewn.pairs, 41);
    let (s, mesh) = (&garment.sewing, &garment.meshes[0]);
    let n = small(mesh.rest.len());
    assert_eq!(
        (s.piece_first[0], s.copy_first[0], s.vertices),
        (0, n, 2 * n)
    );
    // Vertex `k` of the edge with vertex `k` of the edge of the copy: the same index.
    let on_edge = mesh.edge(LEFT as usize);
    let mut sorted = on_edge.to_vec();
    sorted.sort_unstable();
    for (link, &v) in s.pair_links().iter().zip(&sorted) {
        assert_eq!((link.a, link.b), (v, n + v));
    }
    // The copy mirrors the piece about the centre line: the seam is closed on the table.
    assert!(widest(&garment) <= 0.0);
}

#[test]
fn a_twin_without_a_copy_is_not_sewn() {
    let made = [Made::new(rect(0.0, 0.0, 250.0, 400.0)).centre(LEFT, CentreKind::Seam)];
    let seams = [seam(SeamKind::Join, (0, LEFT), (0, LEFT), false, true)];
    let garment = make(&made, &seams, STEP_MM);
    assert_eq!(garment.sewing.links.len(), 0);
    assert_eq!(garment.sewing.unsewn, [0]);
    assert_eq!(garment.sewing.unpaired, 1);
}

#[test]
fn an_open_centre_is_closed() {
    let made = [Made::new(rect(0.0, 0.0, 250.0, 400.0))
        .centre(LEFT, CentreKind::Open)
        .copied()];
    let (garment, sewn) = checked(&made, &[], "open");
    assert_eq!((sewn.pairs, sewn.open), (41, 41));
    assert!(garment.sewing.source.iter().all(|&s| s == OPEN));
    assert!(widest(&garment) <= 0.0);

    // Sewn by the table instead: the same pairs, with the seam as their source.
    let sewn_centre = [Made::new(rect(0.0, 0.0, 250.0, 400.0))
        .centre(LEFT, CentreKind::Seam)
        .copied()];
    let seams = [seam(SeamKind::Join, (0, LEFT), (0, LEFT), false, true)];
    let (twin, _) = checked(&sewn_centre, &seams, "twin");
    assert_eq!(twin.sewing.links, garment.sewing.links);
}

#[test]
fn an_open_centre_below_a_fold_is_closed_between_the_halves() {
    // The left side on the centre: on the fold down to 250 mm, open below (a slit).
    let made = [Made::new(outline(&[
        vec![p(0.0, 0.0)],
        vec![p(0.0, 250.0)],
        vec![p(0.0, 400.0)],
        vec![p(250.0, 400.0)],
        vec![p(250.0, 0.0)],
    ]))
    .centre(0, CentreKind::Fold)
    .centre(1, CentreKind::Open)];
    let (garment, sewn) = checked(&made, &[], "slit");
    let mesh = &garment.meshes[0];
    assert!(mesh.is_unfolded());
    // Fifteen segments: sixteen vertices, the first on the fold and its own image.
    assert_eq!((sewn.pairs, sewn.open), (15, 15));
    for link in garment.sewing.pair_links() {
        assert_eq!(mesh.mirror[link.a as usize], link.b);
    }
    assert!(widest(&garment) < 1e-9);
}

#[test]
fn a_piece_on_the_fold_is_sewn_to_a_mirrored_pair_on_both_halves() {
    // A front on the fold (its left side) and a side panel cut twice.
    let made = [
        Made::new(rect(0.0, 0.0, 200.0, 300.0)).centre(LEFT, CentreKind::Fold),
        Made::new(rect(200.0, 0.0, 150.0, 300.0)).copied(),
    ];
    let seams = [join((0, RIGHT), (1, LEFT))];
    let (garment, sewn) = checked(&made, &seams, "fold and pair");
    assert_eq!(sewn.pairs, 62);
    let (s, front) = (&garment.sewing, &garment.meshes[0]);
    let n = small(front.rest.len());
    let panel = small(garment.meshes[1].rest.len());
    assert_eq!((s.piece_first[1], s.copy_first[1]), (n, n + panel));
    // The traced half with the panel, the mirrored half with its copy.
    for link in s.pair_links() {
        assert!(link.a < n && link.b >= n);
        assert_eq!(
            link.a >= front.mirrored_from,
            link.b >= n + panel,
            "{link:?}"
        );
    }
    assert!(widest(&garment) < 1e-9);
}

#[test]
fn two_pieces_on_the_fold_share_the_pair_on_the_fold() {
    // A yoke over a front, both on the fold: the seam between them reaches the fold, where
    // each has one vertex for its two halves.
    let made = [
        Made::new(rect(0.0, 0.0, 200.0, 100.0)).centre(LEFT, CentreKind::Fold),
        Made::new(rect(0.0, 100.0, 200.0, 300.0)).centre(LEFT, CentreKind::Fold),
    ];
    let seams = [join((0, BOTTOM), (1, TOP))];
    let (_, sewn) = checked(&made, &seams, "two folds");
    assert_eq!(sewn.pairs, 2 * 21 - 1);
    assert_eq!(sewn.corners, 0, "the pair on the fold is written once");
}

#[test]
fn a_piece_cut_once_sewn_to_a_pair_leaves_the_copy_alone() {
    let made = [
        Made::new(rect(0.0, 0.0, 200.0, 300.0)),
        Made::new(rect(200.0, 0.0, 150.0, 300.0)).copied(),
    ];
    let seams = [join((0, RIGHT), (1, LEFT))];
    let garment = make(&made, &seams, STEP_MM);
    assert_eq!(garment.sewing.pairs, 31);
    assert_eq!(garment.sewing.unpaired, 1);
    assert_eq!(garment.sewing.unsewn.len(), 0);
    let n = small(garment.meshes[0].rest.len());
    let panel = small(garment.meshes[1].rest.len());
    assert!(
        garment
            .sewing
            .pair_links()
            .iter()
            .all(|l| l.a < n && (n..n + panel).contains(&l.b))
    );
}

// ---------------------------------------------------------------------------
// Darts
// ---------------------------------------------------------------------------

/// A rectangle with a dart cut from its top: closed at the mouth, 6 mm wide in the middle.
/// Stretches 4 and 5 are its lips.
fn darted() -> PatternPiece {
    let (mouth, apex) = (p(150.0, 0.0), p(150.0, 120.0));
    let mut piece = outline(&[
        vec![p(0.0, 0.0)],
        vec![p(0.0, 200.0)],
        vec![p(300.0, 200.0)],
        vec![p(300.0, 0.0)],
        vec![mouth, p(151.0, 20.0), p(153.0, 70.0)],
        vec![apex, p(147.0, 70.0), p(149.0, 20.0)],
        vec![mouth],
    ]);
    mesh_common::lips(&mut piece, 4, 5);
    piece
}

#[test]
fn the_lips_of_a_dart_are_sewn_from_mouth_to_apex() {
    let made = [Made::new(darted())];
    let seams = [seam(SeamKind::Dart, (0, 4), (0, 5), true, false)];
    let (garment, sewn) = checked(&made, &seams, "dart");
    let mesh = &garment.meshes[0];
    let (first, second) = (mesh.edge(4), mesh.edge(5));
    assert_eq!(first.len(), second.len());
    let n = first.len() - 1;
    // The apex is one vertex, sewn to nothing; every other vertex of a lip has its mate.
    assert_eq!(first[n], second[0]);
    assert_eq!(sewn.pairs, n);
    for (k, link) in garment.sewing.pair_links().iter().enumerate() {
        assert_eq!((link.a, link.b), (first[k], second[n - k]), "pair {k}");
    }
    // The mouth is welded: two vertices at one point. The dart is 6 mm wide at most.
    let rest = garment_rest(&garment.meshes, &garment.sewing);
    assert!(first[0] != second[n] && rest[first[0] as usize] == rest[second[n] as usize]);
    let wide = widest(&garment);
    assert!((5.0..=6.0).contains(&wide), "{wide}");
}

/// A rectangle with a wedge cut from its top, not a piece: a dart drawn as a V. Stretch 4 is
/// the leg the outline enters along (90.6 mm), stretch 5 the leg it leaves along (94.9 mm).
fn wedged() -> PatternPiece {
    outline(&[
        vec![p(0.0, 0.0)],
        vec![p(0.0, 200.0)],
        vec![p(300.0, 200.0)],
        vec![p(300.0, 0.0)],
        vec![p(160.0, 0.0)],
        vec![p(150.0, 90.0)],
        vec![p(120.0, 0.0)],
    ])
}

#[test]
fn the_legs_of_a_v_are_sewn_at_the_same_fraction() {
    let made = [Made::new(wedged())];
    let seams = [seam(SeamKind::Dart, (0, 4), (0, 5), true, false)];
    let (garment, sewn) = checked(&made, &seams, "v");
    let (short, long) = (
        made[0].outline.edges[4].len_mm,
        made[0].outline.edges[5].len_mm,
    );
    assert!(long - short > 4.0, "the legs differ: {short} and {long}");
    // One count for both, that of the shorter: the longer has longer segments.
    assert_eq!(garment.counts.of(0)[4], 9);
    assert_eq!(garment.counts.of(0)[5], 9);
    assert!((sewn.shortest_mm - short / 9.0).abs() < 1e-12);
    assert!((sewn.longest_mm - long / 9.0).abs() < 1e-12);
    // Nine pairs, the apex sewn to nothing. They start open: 40 mm at the mouth.
    assert_eq!(sewn.pairs, 9);
    let rest = garment_rest(&garment.meshes, &garment.sewing);
    let mut sewing = garment.sewing.clone();
    assert!(sewing.pair_links().iter().all(|l| l.rest0 == 0.0));
    let positions: Vec<Vec4> = rest
        .iter()
        .map(|q| q.as_vec2().extend(0.0).extend(1.0))
        .collect();
    sewing.set_start(&positions);
    let start: Vec<f32> = sewing.pair_links().iter().map(|l| l.rest0).collect();
    assert!((start.iter().copied().fold(0.0, f32::max) - 40.0).abs() < 1e-4);
    assert!(start.iter().all(|&d| d > 4.0), "{start:?}");
    assert!(sewing.pair_links().iter().all(|l| l.rest1 == 0.0));
}

// ---------------------------------------------------------------------------
// Corners
// ---------------------------------------------------------------------------

#[test]
fn a_corner_where_two_seams_meet_is_in_two_pairs() {
    // Three pieces round a point: the first is sewn to the second along its right side and
    // to the third along its bottom.
    let made = [
        Made::new(rect(0.0, 0.0, 200.0, 200.0)),
        Made::new(rect(200.0, 0.0, 200.0, 200.0)),
        Made::new(rect(0.0, 200.0, 200.0, 200.0)),
    ];
    let seams = [join((0, RIGHT), (1, LEFT)), join((0, BOTTOM), (2, TOP))];
    let (garment, sewn) = checked(&made, &seams, "corner");
    assert_eq!(sewn.pairs, 42);
    assert_eq!((sewn.corners, sewn.most), (1, 2));
    // Each pair says its seam.
    let s = &garment.sewing;
    assert_eq!(s.source.iter().filter(|&&x| x == 0).count(), 21);
    assert_eq!(s.source.iter().filter(|&&x| x == 1).count(), 21);
}

#[test]
fn two_seams_of_a_run_share_one_pair() {
    // The side of the first piece in two stretches (a dart of the other arrives there), the
    // side of the second in two as well: where they follow each other the same two vertices
    // are the end of one seam and the start of the next.
    let first = outline(&[
        vec![p(0.0, 0.0)],
        vec![p(0.0, 200.0)],
        vec![p(200.0, 200.0)],
        vec![p(200.0, 80.0)],
        vec![p(200.0, 0.0)],
    ]);
    let second = outline(&[
        vec![p(200.0, 0.0)],
        vec![p(200.0, 80.0)],
        vec![p(200.0, 200.0)],
        vec![p(400.0, 200.0)],
        vec![p(400.0, 0.0)],
    ]);
    let made = [Made::new(first), Made::new(second)];
    let seams = [join((0, 2), (1, 1)), join((0, 3), (1, 0))];
    let (garment, sewn) = checked(&made, &seams, "run");
    assert_eq!(sewn.pairs, 13 + 9 - 1);
    assert_eq!(sewn.corners, 0);
    // The shared pair has the lower of the two seams.
    assert_eq!(
        garment.sewing.source.iter().filter(|&&x| x == 0).count(),
        13
    );
    assert!(widest(&garment) < 1e-9);
}

// ---------------------------------------------------------------------------
// Cords
// ---------------------------------------------------------------------------

#[test]
fn a_gathered_free_edge_has_a_cord() {
    // The bottom of a sleeve, gathered by 1.6.
    let made = [Made::new(rect(0.0, 0.0, 320.0, 200.0)).gathered(BOTTOM, 1.6)];
    let (garment, sewn) = checked(&made, &[], "cord");
    assert_eq!((sewn.pairs, sewn.cords), (0, 32));
    let s = &garment.sewing;
    assert_eq!(s.pairs, 0);
    assert!(s.source.iter().all(|&x| x == CORD));
    let on_edge = garment.meshes[0].edge(BOTTOM as usize);
    for (link, w) in s.cord_links().iter().zip(on_edge.windows(2)) {
        assert_eq!((link.a, link.b), (w[0].min(w[1]), w[0].max(w[1])));
        assert!((link.rest0 - 10.0).abs() < 1e-5 && (link.rest1 - 6.25).abs() < 1e-5);
    }
    // The cord is as long as the edge was before it was opened.
    let total: f32 = s.cord_links().iter().map(|l| l.rest1).sum();
    assert!((total - 200.0).abs() < 1e-3);
    // A cord starts from where it is posed, as a pair does (D93): here on a body half as
    // wide as the table. Where it ends is not touched.
    let rest = garment_rest(&garment.meshes, s);
    let posed: Vec<Vec4> = rest
        .iter()
        .map(|q| {
            (q.as_vec2() * glam::Vec2::new(0.5, 1.0))
                .extend(0.0)
                .extend(1.0)
        })
        .collect();
    let mut again = s.clone();
    again.set_start(&posed);
    for (link, before) in again.cord_links().iter().zip(s.cord_links()) {
        assert!((link.rest0 - 5.0).abs() < 1e-5, "{link:?}");
        assert_eq!(link.rest1.to_bits(), before.rest1.to_bits());
        assert_eq!((link.a, link.b), (before.a, before.b));
    }
    // A cord with a vertex past the end of the positions keeps what it had.
    let mut short = s.clone();
    short.set_start(&posed[..1]);
    assert_eq!(short.links, s.links);
}

#[test]
fn a_cord_is_on_both_halves_and_on_the_copy() {
    let made = [
        Made::new(rect(0.0, 0.0, 200.0, 200.0))
            .centre(LEFT, CentreKind::Fold)
            .gathered(BOTTOM, 2.0),
        Made::new(rect(300.0, 0.0, 200.0, 200.0))
            .gathered(BOTTOM, 2.0)
            .copied(),
    ];
    let (garment, sewn) = checked(&made, &[], "cords");
    assert_eq!(sewn.cords, 4 * 20);
    let rest = garment_rest(&garment.meshes, &garment.sewing);
    for link in garment.sewing.cord_links() {
        let chord = rest[link.a as usize].distance(rest[link.b as usize]);
        assert!((f64::from(link.rest0) - chord).abs() < 1e-5);
        assert!((f64::from(link.rest1) - chord / 2.0).abs() < 1e-5);
    }
}

#[test]
fn only_a_free_edge_gathered_has_a_cord() {
    // A ratio on a sewn edge, on a centre, or one that is not above 1: no cord.
    let made = [
        Made::new(rect(0.0, 0.0, 200.0, 200.0))
            .gathered(RIGHT, 1.6)
            .gathered(BOTTOM, 1.0)
            .gathered(TOP, f64::NAN)
            .gathered(LEFT, 1.6)
            .centre(LEFT, CentreKind::Fold),
        Made::new(rect(200.0, 0.0, 200.0, 200.0))
            .gathered(BOTTOM, 0.5)
            .gathered(TOP, f64::INFINITY),
    ];
    let seams = [join((0, RIGHT), (1, LEFT))];
    let garment = make(&made, &seams, STEP_MM);
    assert_eq!(garment.sewing.cord_links().len(), 0);
}

// ---------------------------------------------------------------------------
// Buffers
// ---------------------------------------------------------------------------

#[test]
fn the_same_bytes_whatever_the_buffers_held() {
    let big = [
        Made::new(rect(0.0, 0.0, 300.0, 400.0))
            .centre(LEFT, CentreKind::Seam)
            .gathered(BOTTOM, 1.5)
            .copied(),
        Made::new(rect(300.0, 0.0, 300.0, 400.0)).copied(),
    ];
    let big_seams = [
        join((0, RIGHT), (1, LEFT)),
        seam(SeamKind::Join, (0, LEFT), (0, LEFT), false, true),
    ];
    let small_one = [Made::new(darted())];
    let small_seams = [seam(SeamKind::Dart, (0, 4), (0, 5), true, false)];

    let a = make(&big, &big_seams, STEP_MM);
    let b = make(&small_one, &small_seams, STEP_MM);
    // The same buffers through the other garment and back.
    let mut counts = b.counts.clone();
    let mut sewing = b.sewing.clone();
    edge_counts(&inputs(&big), &big_seams, STEP_MM, &mut counts);
    sew(&inputs(&big), &a.meshes, &big_seams, &mut sewing);
    assert_eq!(counts, a.counts);
    assert_eq!(bytes(&sewing), bytes(&a.sewing));
    edge_counts(&inputs(&small_one), &small_seams, STEP_MM, &mut counts);
    sew(&inputs(&small_one), &b.meshes, &small_seams, &mut sewing);
    assert_eq!(counts, b.counts);
    assert_eq!(bytes(&sewing), bytes(&b.sewing));
    // A slice of references is read as one of meshes.
    let refs: Vec<&SimMesh> = b.meshes.iter().collect();
    sew(&inputs(&small_one), &refs, &small_seams, &mut sewing);
    assert_eq!(bytes(&sewing), bytes(&b.sewing));
}

#[test]
fn meshes_made_with_other_counts_are_not_sewn() {
    let made = [
        Made::new(rect(0.0, 0.0, 300.0, 200.0)),
        Made::new(rect(300.0, 0.0, 300.0, 320.0)),
    ];
    let seams = [join((0, RIGHT), (1, LEFT))];
    // Each stretch counted on its own: 20 and 32.
    let garment = make(&made, &[], STEP_MM);
    let mut sewing = Sewing::new();
    sew(&inputs(&made), &garment.meshes, &seams, &mut sewing);
    assert_eq!(sewing.unsewn, [0]);
    assert_eq!(sewing.links.len(), 0);
    // A piece without its mesh: the same, and no vertex of its own.
    let good = make(&made, &seams, STEP_MM);
    let meshes = [good.meshes[0].clone(), SimMesh::new()];
    sew(&inputs(&made), &meshes, &seams, &mut sewing);
    assert_eq!(sewing.unsewn, [0]);
    assert_eq!(sewing.vertices, small(meshes[0].rest.len()));
    sew(&inputs(&made), &meshes[..1], &seams, &mut sewing);
    assert_eq!(sewing.unsewn, [0]);
}

fn small(n: usize) -> u32 {
    u32::try_from(n).expect("few vertices")
}

// ---------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// A ring of panels of any width, each sewn to the next along sides of lengths up to three
    /// to one (one gathered onto the other), cut once or twice, at any step: the invariants hold,
    /// the two sides of every seam have the count of the shorter, and the pairs are one per
    /// vertex of a side, twice for a mirrored pair.
    #[test]
    fn a_ring_of_panels_is_sewn_all_round(
        panels in prop::collection::vec((40.0..260.0_f64, 30.0..400.0_f64, 0.34..3.0_f64), 2..5),
        copy in any::<bool>(),
        step in 6.0..25.0_f64,
    ) {
        // The right side of panel `i` is `k` times the left side of the next. A side
        // gathered onto one more than three times shorter has segments over ten times those
        // of the top beside it: outside the domain of `mesh_piece`, refused as uneven
        // (`MIN_SEGMENT_RATIO`). The product gathers by 6 at most (`MAX_SPREAD`).
        let panels: Vec<(f64, f64, f64)> = panels
            .iter()
            .enumerate()
            .map(|(i, &(w, l, k))| (w, l, k * panels[(i + 1) % panels.len()].1))
            .collect();
        // Panel `i`: a quadrilateral whose left side is `l` long and whose right side is
        // `r` long, both from the top.
        let made: Vec<Made> = panels
            .iter()
            .enumerate()
            .map(|(i, &(w, l, r))| {
                #[allow(clippy::cast_precision_loss)]
                let x = 1000.0 * i as f64;
                let piece = outline(&[
                    vec![p(x, 0.0)],
                    vec![p(x, l)],
                    vec![p(x + w, r)],
                    vec![p(x + w, 0.0)],
                ]);
                let piece = Made::new(piece);
                if copy { piece.copied() } else { piece }
            })
            .collect();
        let count = small(made.len());
        let seams: Vec<Seam> = (0..count)
            .map(|i| join((i, RIGHT), ((i + 1) % count, LEFT)))
            .collect();
        let garment = make(&made, &seams, step);
        let sewn = check_sewing(&inputs(&made), &garment.meshes, &seams, &garment.sewing, "ring");
        let mut pairs = 0;
        for (i, &(_, _, r)) in panels.iter().enumerate() {
            let next = (i + 1) % panels.len();
            let n = segments(r.min(panels[next].1), step);
            prop_assert_eq!(garment.counts.of(i)[RIGHT as usize], n);
            prop_assert_eq!(garment.counts.of(next)[LEFT as usize], n);
            pairs += (n as usize + 1) * if copy { 2 } else { 1 };
        }
        prop_assert_eq!(sewn.pairs, pairs);
        prop_assert_eq!(sewn.corners, 0);
        // Made again in the same buffers: the same bytes.
        let mut again = garment.sewing.clone();
        sew(&inputs(&made), &garment.meshes, &seams, &mut again);
        prop_assert_eq!(bytes(&again), bytes(&garment.sewing));
    }
}
