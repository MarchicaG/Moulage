//! The mesh of a piece (M4-T01, D62): shapes with a known answer, the degenerate ones, and
//! the invariants on outlines drawn at random.

#[allow(dead_code)]
mod mesh_common;

use glam::DVec2;
use mesh_common::{bytes, check, check_places, lips, outline, quality};
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_sim::mesh::{
    Diagonals, GRAIN_UP, MeshError, MeshInput, MeshWorkspace, SimMesh, mesh_piece, segments,
};
use proptest::prelude::*;

/// The lattice these tests were written for, mm: they test the mesher on shapes of
/// their own, not the step of the product (`mou_sim::mesh::STEP_MM`, 15 mm since D77).
const STEP_MM: f64 = 10.0;

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// A small count as a number.
fn real(k: usize) -> f64 {
    f64::from(u32::try_from(k).expect("a small count"))
}

/// The counts of the stretches of `piece` on their own.
fn own_counts(piece: &PatternPiece) -> Vec<u32> {
    piece
        .edges
        .iter()
        .map(|e| segments(e.len_mm, STEP_MM))
        .collect()
}

fn input<'a>(piece: &'a PatternPiece, counts: &'a [u32]) -> MeshInput<'a> {
    MeshInput {
        piece,
        counts,
        centre: &[],
        grain: GRAIN_UP,
        step_mm: STEP_MM,
        diagonals: Diagonals::Alternate,
    }
}

fn meshed(input: &MeshInput<'_>) -> SimMesh {
    let mut mesh = SimMesh::new();
    mesh_piece(input, &mut MeshWorkspace::new(), &mut mesh).expect("a mesh");
    mesh
}

/// A rectangle `w` by `h`, counter-clockwise as seen on the table: down the left side, along
/// the bottom, up the right side, back along the top.
fn rectangle(w: f64, h: f64) -> PatternPiece {
    outline(&[
        vec![p(0.0, 0.0)],
        vec![p(0.0, h)],
        vec![p(w, h)],
        vec![p(w, 0.0)],
    ])
}

/// A closed line of `n` points around the origin whose radius waves, as one stretch per
/// quarter.
fn blob(radius: f64, wave: f64, lobes: f64, n: usize) -> PatternPiece {
    let point = |k: usize| {
        let a = std::f64::consts::TAU * real(k) / real(n);
        let r = radius * (1.0 + wave * (lobes * a).sin());
        // Clockwise in the numbers: counter-clockwise as seen with y down.
        p(r * a.cos() + 2.0 * radius, -r * a.sin() + 2.0 * radius)
    };
    let quarter = n / 4;
    let stretches: Vec<Vec<DVec2>> = (0..4)
        .map(|q| (q * quarter..(q + 1) * quarter).map(point).collect())
        .collect();
    outline(&stretches)
}

#[test]
fn a_rectangle_is_its_lattice() {
    let piece = rectangle(300.0, 200.0);
    let counts = own_counts(&piece);
    let input = input(&piece, &counts);
    let mesh = meshed(&input);
    check(&mesh, &input, "rectangle");
    check_places(&mesh, &input, &[], "rectangle");
    let q = quality(&mesh);
    println!("rectangle: {q:?}");
    assert!((mesh.area() - 60_000.0).abs() < 1e-6);
    assert!(q.min_deg >= 30.0, "{q:?}");
}

/// A rectangle 300 by 200 with a dart cut in from the middle of its top side, 120 mm deep.
/// `right` is the lip on the right as seen on the table, from the mouth to the apex, the
/// two included; `left` the other lip, from the apex to the mouth. Stretches: left side,
/// bottom, right side, top right, right lip (4), left lip (5), top left.
fn darted(right: &[DVec2], left: &[DVec2]) -> PatternPiece {
    let mut piece = outline(&[
        vec![p(0.0, 0.0)],
        vec![p(0.0, 200.0)],
        vec![p(300.0, 200.0)],
        vec![p(300.0, 0.0)],
        right[..right.len() - 1].to_vec(),
        left[..left.len() - 1].to_vec(),
        vec![*left.last().expect("a lip")],
    ]);
    lips(&mut piece, 4, 5);
    piece
}

/// The counts of a piece with the dart of [`darted`]: the two lips alike.
fn dart_counts(piece: &PatternPiece) -> Vec<u32> {
    let mut counts = own_counts(piece);
    counts[5] = counts[4];
    counts
}

/// Meshes a darted rectangle, checks it, and returns the mesh with the vertices of its two
/// lips, the left one turned round: `lips[k]` are the two vertices sewn together.
fn dart_mesh(right: &[DVec2], left: &[DVec2], what: &str) -> (SimMesh, Vec<[u32; 2]>) {
    let piece = darted(right, left);
    let counts = dart_counts(&piece);
    let input = input(&piece, &counts);
    let mesh = meshed(&input);
    check(&mesh, &input, what);
    check_places(&mesh, &input, &[5], what);
    let pairs: Vec<[u32; 2]> = mesh
        .edge(4)
        .iter()
        .zip(mesh.edge(5).iter().rev())
        .map(|(&a, &b)| [a, b])
        .collect();
    // The lips share the apex and nothing else, wherever they are.
    let (last, rest) = pairs.split_last().expect("a lip");
    assert_eq!(last[0], last[1], "{what}: one apex");
    for pair in rest {
        assert_ne!(
            pair[0], pair[1],
            "{what}: the lips are two lines of vertices"
        );
    }
    (mesh, pairs)
}

#[test]
fn a_narrow_dart_keeps_its_eye_open() {
    // The back dart of the bodice at size 38: a mouth of 1.3 mm.
    let apex = p(150.0, 120.0);
    let (mesh, pairs) = dart_mesh(&[p(150.65, 0.0), apex], &[apex, p(149.35, 0.0)], "narrow");
    assert!((mesh.area() - (60_000.0 - 0.5 * 1.3 * 120.0)).abs() < 1e-6);
    for pair in &pairs[..pairs.len() - 1] {
        let [a, b] = pair.map(|v| mesh.rest[v as usize]);
        assert!(a.x > b.x, "the lips stay on their sides");
    }
    let q = quality(&mesh);
    assert!(q.under_20 < 0.01, "{q:?}");
}

#[test]
fn a_dart_closed_at_the_mouth_is_two_vertices_there() {
    // "A fuso": closed at the mouth, 9 mm wide in the middle (the skirt at size 54).
    let (mouth, apex) = (p(150.0, 0.0), p(150.0, 120.0));
    let (mesh, pairs) = dart_mesh(
        &[mouth, p(154.5, 60.0), apex],
        &[apex, p(145.5, 60.0), mouth],
        "closed mouth",
    );
    let [a, b] = pairs[0].map(|v| mesh.rest[v as usize]);
    assert_eq!(a, b, "the mouth is one point");
    assert!((mesh.area() - (60_000.0 - 0.5 * 9.0 * 120.0)).abs() < 1e-6);
}

#[test]
fn a_dart_closed_along_a_stretch_is_cut_there() {
    // Closed from the mouth down a bent line, then open: the chords of the two lips lie on
    // each other where the lips do.
    let (mouth, apex) = (p(150.0, 0.0), p(150.0, 120.0));
    let shared = [
        mouth,
        p(152.0, 9.0),
        p(149.0, 21.0),
        p(151.0, 33.0),
        p(150.0, 45.0),
    ];
    let mut right = shared.to_vec();
    right.extend([p(153.0, 80.0), apex]);
    let mut left = vec![apex, p(147.0, 80.0)];
    left.extend(shared.iter().rev());
    let (mesh, pairs) = dart_mesh(&right, &left, "closed stretch");
    let same = pairs
        .iter()
        .filter(|pair| mesh.rest[pair[0] as usize] == mesh.rest[pair[1] as usize])
        .count();
    // Mouth, apex, and the vertices down to 45 mm: the lips are about 125 mm in 12 segments.
    assert!(same >= 5, "{same} pairs of the lips coincide");
    for pair in &pairs {
        let [a, b] = pair.map(|v| mesh.rest[v as usize]);
        assert!(a.x >= b.x, "the lips stay on their sides");
    }
}

#[test]
fn a_dart_closed_all_along_is_a_cut() {
    let line = [
        p(150.0, 0.0),
        p(151.0, 40.0),
        p(149.0, 80.0),
        p(150.0, 120.0),
    ];
    let back: Vec<DVec2> = line.iter().rev().copied().collect();
    let (mesh, pairs) = dart_mesh(&line, &back, "cut");
    for pair in &pairs {
        assert_eq!(mesh.rest[pair[0] as usize], mesh.rest[pair[1] as usize]);
    }
    assert!((mesh.area() - 60_000.0).abs() < 1e-6);
}

#[test]
fn the_two_sides_of_a_tube_are_sampled_each_by_its_own_length() {
    // A piece that goes round something is sewn to itself along the line that opens it: its
    // two sides are on the same arc of the cut, as lips are, but far apart on the pattern
    // and not the same points. Here the right side bends and the left one is straight.
    let mut piece = outline(&[
        vec![p(0.0, 0.0)],
        vec![p(0.0, 200.0)],
        vec![p(300.0, 200.0), p(320.0, 100.0)],
        vec![p(300.0, 0.0), p(150.0, -1.0)],
    ]);
    lips(&mut piece, 0, 2);
    // As many points on the two sides, and the same count.
    piece.points.insert(1, p(0.0, 20.0));
    for (e, edge) in piece.edges.iter_mut().enumerate() {
        edge.line = edge.line.start + u32::from(e > 0)..edge.line.end + 1;
    }
    assert_eq!(piece.edges[0].line.len(), piece.edges[2].line.len());
    let mut counts = own_counts(&piece);
    counts[0] = counts[2];
    let input = input(&piece, &counts);
    let mesh = meshed(&input);
    check(&mesh, &input, "tube");
    check_places(&mesh, &input, &[], "tube");
}

#[test]
fn lips_that_cross_are_refused() {
    let apex = p(150.0, 120.0);
    // The lip on the right starts on the left of the other.
    let piece = darted(
        &[p(149.0, 0.0), p(153.0, 60.0), apex],
        &[apex, p(147.0, 60.0), p(151.0, 0.0)],
    );
    let counts = dart_counts(&piece);
    let mut mesh = SimMesh::new();
    let done = mesh_piece(
        &input(&piece, &counts),
        &mut MeshWorkspace::new(),
        &mut mesh,
    );
    assert!(matches!(done, Err(MeshError::Crossing { .. })), "{done:?}");
    assert!(mesh.rest.is_empty() && mesh.triangles.is_empty());
}

#[test]
fn a_border_finer_or_coarser_than_the_step_is_graded() {
    // The bottom side at half the vertices of the step, and at up to five times as many:
    // the short side of a gathered seam. And a stretch of 1.4 mm across a corner.
    for factor in [0.5, 1.0, 1.5, 2.0, 3.0, 5.0] {
        let piece = outline(&[
            vec![p(0.0, 0.0)],
            vec![p(0.0, 200.0)],
            vec![p(300.0, 200.0)],
            vec![p(300.0, 1.0)],
            vec![p(299.0, 0.0)],
        ]);
        let mut counts = own_counts(&piece);
        counts[1] = segments(piece.edges[1].len_mm * factor, STEP_MM);
        let input = input(&piece, &counts);
        let mesh = meshed(&input);
        let what = format!("bottom side x{factor}");
        check(&mesh, &input, &what);
        check_places(&mesh, &input, &[], &what);
        let q = quality(&mesh);
        // The short stretch has a long one on either side: the triangles on it cannot be
        // good, whatever is put inside. Nothing else is under 20 degrees.
        assert!(q.under_20 < 0.002, "{what}: {q:?}");
        assert!(q.under_30 < 0.03, "{what}: {q:?}");
    }
}

#[test]
fn the_lattice_follows_the_grain() {
    // The same rectangle turned by 30 degrees with its grain: the same mesh, turned.
    let upright = rectangle(300.0, 200.0);
    let counts = own_counts(&upright);
    let straight = meshed(&input(&upright, &counts));
    let turn = DVec2::from_angle(30_f64.to_radians());
    let turned = outline(&[
        vec![turn.rotate(p(0.0, 0.0)) + p(200.0, 0.0)],
        vec![turn.rotate(p(0.0, 200.0)) + p(200.0, 0.0)],
        vec![turn.rotate(p(300.0, 200.0)) + p(200.0, 0.0)],
        vec![turn.rotate(p(300.0, 0.0)) + p(200.0, 0.0)],
    ]);
    let input = MeshInput {
        grain: turn.rotate(GRAIN_UP) * 3.0,
        ..input(&turned, &counts)
    };
    let mesh = meshed(&input);
    check(&mesh, &input, "turned");
    assert_eq!(mesh.rest.len(), straight.rest.len());
    assert_eq!(mesh.triangles.len(), straight.triangles.len());
    // In the cloth every side runs along the weft, the warp or the bias, a step long.
    for t in &mesh.triangles {
        for k in 0..3 {
            let side = mesh.fabric[t[(k + 1) % 3] as usize] - mesh.fabric[t[k] as usize];
            let (x, y) = (side.x.abs() / STEP_MM, side.y.abs() / STEP_MM);
            let on_lattice = |v: f64| (v - v.round()).abs() < 1e-9 && v.round() <= 1.0;
            assert!(on_lattice(x) && on_lattice(y), "side {side:?} in the cloth");
        }
    }
    // The cloth frame is the table turned: lengths are kept.
    for t in &mesh.triangles {
        let (a, b) = (t[0] as usize, t[1] as usize);
        let on_table = mesh.rest[a].distance(mesh.rest[b]);
        assert!((on_table - mesh.fabric[a].distance(mesh.fabric[b])).abs() < 1e-9);
    }
}

/// How many triangles each vertex is in.
fn valences(mesh: &SimMesh) -> Vec<u32> {
    let mut valence = vec![0; mesh.rest.len()];
    for t in &mesh.triangles {
        for &v in t {
            valence[v as usize] += 1;
        }
    }
    valence
}

#[test]
fn the_cells_take_the_diagonal_asked() {
    let piece = rectangle(300.0, 200.0);
    let counts = own_counts(&piece);
    let inside = |mesh: &SimMesh| -> Vec<u32> {
        let valence = valences(mesh);
        (0..mesh.rest.len())
            .filter(|&v| {
                let q = mesh.rest[v];
                q.x > 25.0 && q.x < 275.0 && q.y > 25.0 && q.y < 175.0
            })
            .map(|v| valence[v])
            .collect()
    };
    let alternate = inside(&meshed(&input(&piece, &counts)));
    assert!(alternate.iter().all(|&n| n == 4 || n == 8), "{alternate:?}");
    let (four, eight) = (
        alternate.iter().filter(|&&n| n == 4).count(),
        alternate.iter().filter(|&&n| n == 8).count(),
    );
    assert!(
        four.abs_diff(eight) <= alternate.len() / 10,
        "{four} and {eight}"
    );
    let same = inside(&meshed(&MeshInput {
        diagonals: Diagonals::Same,
        ..input(&piece, &counts)
    }));
    assert!(same.iter().all(|&n| n == 6), "{same:?}");
}

/// Every side shared by two triangles is Delaunay: the far corner of each is not inside the
/// circle of the other. With the exact predicate, in the cloth (for the upright grain the
/// table with y up, to the bit). The sides of the border are not shared.
fn check_delaunay(mesh: &SimMesh, what: &str) {
    use std::collections::BTreeMap;
    let mut across: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for t in &mesh.triangles {
        for k in 0..3 {
            across.insert((t[k], t[(k + 1) % 3]), t[(k + 2) % 3]);
        }
    }
    let coord = |v: u32| robust::Coord {
        x: mesh.fabric[v as usize].x,
        y: mesh.fabric[v as usize].y,
    };
    for (&(a, b), &c) in &across {
        if let Some(&d) = across.get(&(b, a)) {
            let inside = robust::incircle(coord(a), coord(b), coord(c), coord(d));
            assert!(
                inside <= 0.0,
                "{what}: side {a}-{b} is not Delaunay ({inside})"
            );
        }
    }
}

#[test]
fn the_triangulation_is_delaunay() {
    for (name, piece) in [
        ("blob", blob(150.0, 0.15, 3.0, 400)),
        ("wavy blob", blob(220.0, 0.2, 7.0, 1500)),
        ("thin", rectangle(300.0, 12.0)),
    ] {
        let counts = own_counts(&piece);
        let input = input(&piece, &counts);
        let mesh = meshed(&input);
        check(&mesh, &input, name);
        check_delaunay(&mesh, name);
    }
    let apex = p(150.0, 120.0);
    let piece = darted(&[p(152.0, 0.0), apex], &[apex, p(148.0, 0.0)]);
    let counts = dart_counts(&piece);
    check_delaunay(&meshed(&input(&piece, &counts)), "dart");
}

#[test]
fn smooth_outlines_have_good_triangles() {
    for (name, piece) in [
        ("blob", blob(150.0, 0.15, 3.0, 400)),
        ("big blob", blob(400.0, 0.1, 5.0, 2000)),
        ("wavy blob", blob(220.0, 0.2, 7.0, 1500)),
        ("thin", rectangle(300.0, 12.0)),
        ("tiny", rectangle(4.0, 3.0)),
    ] {
        let counts = own_counts(&piece);
        let input = input(&piece, &counts);
        let mesh = meshed(&input);
        check(&mesh, &input, name);
        check_places(&mesh, &input, &[], name);
        let q = quality(&mesh);
        assert!(q.min_deg >= 20.0 && q.under_30 < 0.01, "{name}: {q:?}");
    }
}

#[test]
fn a_side_in_one_segment_crosses_the_whole_lattice() {
    // Found by `a_rough_outline_is_meshed`: with three vertices on the border the lattice is
    // triangulated with the corners of the box, and each side then crosses edges that end
    // on a corner of the box.
    let piece = outline(&[
        vec![p(290.0, 124.0)],
        vec![p(107.8, 283.0)],
        vec![p(244.1, 269.1)],
    ]);
    let counts = [1, 1, 1];
    let input = input(&piece, &counts);
    let mesh = meshed(&input);
    check(&mesh, &input, "three vertices");
    check_places(&mesh, &input, &[], "three vertices");
    assert!(
        mesh.rest.len() > 30,
        "the lattice is inside: {}",
        mesh.rest.len()
    );
}

// ---------------------------------------------------------------------------
// The fold and the mirrored copy
// ---------------------------------------------------------------------------

/// The right half of a piece 300 wide and 200 high, its left side on the fold (stretch 0).
fn half_rectangle() -> (PatternPiece, Vec<Option<CentreKind>>) {
    let piece = outline(&[
        vec![p(100.0, 0.0)],
        vec![p(100.0, 200.0)],
        vec![p(250.0, 200.0)],
        vec![p(250.0, 0.0)],
    ]);
    (piece, vec![Some(CentreKind::Fold), None, None, None])
}

#[test]
fn a_piece_on_the_fold_is_meshed_whole() {
    let (piece, centre) = half_rectangle();
    let counts = own_counts(&piece);
    let half = meshed(&input(&piece, &counts));
    let input = MeshInput {
        centre: &centre,
        ..input(&piece, &counts)
    };
    let mesh = meshed(&input);
    check(&mesh, &input, "fold");
    assert!(mesh.is_unfolded());
    assert!((mesh.area() - 60_000.0).abs() < 1e-6);
    assert_eq!(mesh.mirrored_from as usize, half.rest.len());
    assert_eq!(mesh.first_half as usize, half.triangles.len());
    assert_eq!(
        mesh.rest[..half.rest.len()],
        half.rest[..],
        "the traced half is as traced"
    );
    // The fold has 20 segments: 21 vertices are their own image.
    let shared = (0..mesh.rest.len())
        .filter(|&v| mesh.mirror[v] as usize == v)
        .count();
    assert_eq!(shared, 21);
    assert_eq!(mesh.rest.len(), 2 * half.rest.len() - 21);
    for v in 0..mesh.rest.len() {
        let (q, image) = (mesh.rest[v], mesh.rest[mesh.mirror[v] as usize]);
        assert_eq!(image, p(200.0 - q.x, q.y), "vertex {v}");
        let (f, g) = (mesh.fabric[v], mesh.fabric[mesh.mirror[v] as usize]);
        assert_eq!(g, p(200.0 - f.x, f.y), "the cloth goes on across the fold");
    }
    assert_eq!(
        mesh.mirrored_edge(0),
        mesh.edge(0),
        "the fold is its own image"
    );
    assert_eq!(half.mirrored_edge(0), &[] as &[u32]);
}

#[test]
fn a_dart_cut_in_from_the_fold_is_mirrored_with_it() {
    // The fold in two parts, a dart between them: closed at its mouth, on the fold.
    let (mouth, apex) = (p(100.0, 100.0), p(170.0, 100.0));
    let mut piece = outline(&[
        vec![p(100.0, 0.0)],
        vec![mouth, p(135.0, 97.0)],
        vec![apex, p(135.0, 103.0)],
        vec![mouth],
        vec![p(100.0, 200.0)],
        vec![p(250.0, 200.0)],
        vec![p(250.0, 0.0)],
    ]);
    lips(&mut piece, 1, 2);
    let mut counts = own_counts(&piece);
    counts[2] = counts[1];
    let fold = Some(CentreKind::Fold);
    let centre = [fold, None, None, fold, None, None, None];
    let input = MeshInput {
        centre: &centre,
        ..input(&piece, &counts)
    };
    let mesh = meshed(&input);
    check(&mesh, &input, "dart on the fold");
    // The two vertices of the mouth are both on the fold, at one point.
    let (above, below) = (mesh.edge(1)[0], mesh.edge(3)[0]);
    assert_ne!(above, below);
    assert_eq!(mesh.rest[above as usize], mesh.rest[below as usize]);
    assert_eq!(mesh.mirror[above as usize], above);
    assert_eq!(mesh.mirror[below as usize], below);
    // The eye of the dart, twice, less the corners the chords cut off the bend of each lip
    // (about 2 mm² each).
    let eye = 0.5 * 6.0 * 70.0;
    assert!(
        (mesh.area() - 2.0 * (30_000.0 - eye)).abs() < 10.0,
        "{}",
        mesh.area()
    );
}

#[test]
fn a_fold_that_is_not_one_is_refused() {
    let (piece, _) = half_rectangle();
    let counts = own_counts(&piece);
    // The bottom side is not on the line of the left one.
    let fold = Some(CentreKind::Fold);
    let centre = [fold, fold, None, None];
    let input = MeshInput {
        centre: &centre,
        ..input(&piece, &counts)
    };
    let mut mesh = SimMesh::new();
    let done = mesh_piece(&input, &mut MeshWorkspace::new(), &mut mesh);
    assert!(matches!(done, Err(MeshError::Fold(_))), "{done:?}");
}

#[test]
fn the_mirrored_copy_is_the_mesh_seen_in_a_mirror() {
    let apex = p(150.0, 120.0);
    let piece = darted(&[p(152.0, 0.0), apex], &[apex, p(148.0, 0.0)]);
    let counts = dart_counts(&piece);
    let mesh = meshed(&input(&piece, &counts));
    let mut copy = SimMesh::new();
    mesh.write_mirrored(&mut copy);
    mesh_common::check_copy(&mesh, &copy, "copy");
    let mut back = SimMesh::new();
    copy.write_mirrored(&mut back);
    assert_eq!(back, mesh, "twice is the piece again");
}

// ---------------------------------------------------------------------------
// What is refused, and what does not depend on the buffers
// ---------------------------------------------------------------------------

#[test]
#[allow(clippy::too_many_lines)]
fn malformed_input_is_refused() {
    let piece = rectangle(300.0, 200.0);
    let counts = own_counts(&piece);
    let good = input(&piece, &counts);
    let mut ws = MeshWorkspace::new();
    let mut mesh = SimMesh::new();
    let mut refused = |input: &MeshInput<'_>, what: &str| {
        let done = mesh_piece(input, &mut ws, &mut mesh);
        assert_eq!(done, Err(MeshError::Malformed), "{what}");
        assert!(mesh.rest.is_empty() && mesh.triangles.is_empty(), "{what}");
    };
    refused(
        &MeshInput {
            counts: &counts[..3],
            ..good
        },
        "a count missing",
    );
    refused(
        &MeshInput {
            counts: &[30, 0, 30, 20],
            ..good
        },
        "a count of zero",
    );
    refused(
        &MeshInput {
            step_mm: 0.0,
            ..good
        },
        "no step",
    );
    refused(
        &MeshInput {
            step_mm: f64::NAN,
            ..good
        },
        "a step that is no number",
    );
    refused(
        &MeshInput {
            grain: DVec2::ZERO,
            ..good
        },
        "no grain",
    );
    let mut open = piece.clone();
    open.points.pop();
    refused(
        &MeshInput {
            piece: &open,
            ..good
        },
        "an open outline",
    );
    let mut broken = piece.clone();
    broken.points[1].x = f64::INFINITY;
    refused(
        &MeshInput {
            piece: &broken,
            ..good
        },
        "a point at infinity",
    );
    let mut gap = piece.clone();
    gap.edges[1].line.start += 1;
    refused(
        &MeshInput {
            piece: &gap,
            ..good
        },
        "stretches that do not follow each other",
    );
    // Clockwise as seen on the table.
    let backwards = outline(&[
        vec![p(0.0, 0.0)],
        vec![p(300.0, 0.0)],
        vec![p(300.0, 200.0)],
        vec![p(0.0, 200.0)],
    ]);
    refused(
        &MeshInput {
            piece: &backwards,
            ..good
        },
        "the wrong way round",
    );
    refused(
        &MeshInput {
            piece: &PatternPiece::new(),
            counts: &[],
            ..good
        },
        "no outline",
    );

    let done = mesh_piece(
        &MeshInput {
            step_mm: 1e-4,
            ..good
        },
        &mut ws,
        &mut mesh,
    );
    assert_eq!(done, Err(MeshError::TooFine));
    // And the workspace is none the worse.
    mesh_piece(&good, &mut ws, &mut mesh).expect("a mesh");
    assert_eq!(bytes(&mesh), bytes(&meshed(&good)));
}

#[test]
fn an_outline_that_crosses_itself_is_refused() {
    // A bow tie: its two halves run opposite ways.
    let piece = outline(&[
        vec![p(0.0, 0.0)],
        vec![p(100.0, 100.0)],
        vec![p(100.0, 0.0)],
        vec![p(0.0, 100.0)],
    ]);
    let counts = own_counts(&piece);
    let mut mesh = SimMesh::new();
    let done = mesh_piece(
        &input(&piece, &counts),
        &mut MeshWorkspace::new(),
        &mut mesh,
    );
    assert!(
        matches!(done, Err(MeshError::Crossing { .. } | MeshError::Malformed)),
        "{done:?}"
    );
    // A corner of the border inside another segment of it.
    let piece = outline(&[
        vec![p(0.0, 0.0)],
        vec![p(0.0, 100.0)],
        vec![p(100.0, 100.0)],
        vec![p(100.0, 0.0)],
        vec![p(50.0, 0.0)],
        vec![p(50.0, 100.0)],
        vec![p(50.0, 0.0)],
    ]);
    let counts = [10, 1, 10, 5, 10, 10, 5];
    let done = mesh_piece(
        &input(&piece, &counts),
        &mut MeshWorkspace::new(),
        &mut mesh,
    );
    assert!(matches!(done, Err(MeshError::Crossing { .. })), "{done:?}");
    // A piece pinched to a point: two squares that share a corner, the line going round
    // one and then the other. Each is counter-clockwise and nothing crosses, but at the
    // corner the piece goes on on both sides: no vertex there is the corner of one part.
    let piece = outline(&[
        vec![p(0.0, 0.0)],
        vec![p(0.0, 100.0)],
        vec![p(100.0, 100.0)],
        vec![p(100.0, 200.0)],
        vec![p(200.0, 200.0)],
        vec![p(200.0, 100.0)],
        vec![p(100.0, 100.0)],
        vec![p(100.0, 0.0)],
    ]);
    let counts = own_counts(&piece);
    let done = mesh_piece(
        &input(&piece, &counts),
        &mut MeshWorkspace::new(),
        &mut mesh,
    );
    assert!(matches!(done, Err(MeshError::Crossing { .. })), "{done:?}");
    // A piece that covers a part of the table twice: round the square two times.
    let square = [p(0.0, 0.0), p(0.0, 100.0), p(100.0, 100.0), p(100.0, 0.0)];
    let twice: Vec<Vec<DVec2>> = square.iter().chain(&square).map(|&q| vec![q]).collect();
    let piece = outline(&twice);
    let counts = own_counts(&piece);
    let done = mesh_piece(
        &input(&piece, &counts),
        &mut MeshWorkspace::new(),
        &mut mesh,
    );
    assert!(matches!(done, Err(MeshError::Crossing { .. })), "{done:?}");
}

#[test]
fn a_spike_a_hair_wide_is_refused() {
    // Seed `8c18bd22…` of `any_closed_line_is_meshed_or_refused`. The last side runs from
    // (38, 4) back to (5, 1) over the first, which goes out to (27, 3): on the integers the
    // three are in line, scaled by 10.5466… vertex 1 is 2.6e-15 mm off the last side. The
    // exact predicates see a spike that thin and nothing wrong with it; the triangle of
    // vertices 0, 1 and 7 is counter-clockwise, exactly, and flat in any rounding.
    let corners = [
        (5, 1),
        (27, 3),
        (0, 1),
        (0, 2),
        (0, 3),
        (0, 4),
        (0, 5),
        (38, 4),
    ];
    let scale = 10.546_626_567_311_359;
    let at = |k: usize| p(f64::from(corners[k].0), f64::from(corners[k].1)) * scale;
    let piece = outline(&(0..corners.len()).map(|k| vec![at(k)]).collect::<Vec<_>>());
    let coord = |q: DVec2| robust::Coord { x: q.x, y: q.y };
    let exact = robust::orient2d(coord(at(0)), coord(at(1)), coord(at(7)));
    assert!(exact < 0.0 && exact > -1e-11, "{exact}");
    assert_eq!((at(1) - at(0)).perp_dot(at(7) - at(0)), 0.0);
    // One segment a side (the seed), and the sides counted by the step: refused either way.
    for counts in [vec![1; corners.len()], own_counts(&piece)] {
        let input = MeshInput {
            step_mm: 10.0,
            ..input(&piece, &counts)
        };
        let mut mesh = SimMesh::new();
        let done = mesh_piece(&input, &mut MeshWorkspace::new(), &mut mesh);
        assert!(matches!(done, Err(MeshError::Crossing { .. })), "{done:?}");
        assert!(mesh.rest.is_empty() && mesh.triangles.is_empty());
    }
}

#[test]
fn a_stretch_far_shorter_than_its_neighbours_is_refused() {
    // Seed `01992162…` of `a_smooth_outline_is_meshed_well`, shrunk: a circle of 60 mm,
    // a stretch of one point of the outline (0.58 mm, one segment) between stretches counted
    // at 8 to 15 mm. Meshed, 1.01% of its angles were under 20 degrees, the smallest 5.2.
    let shape = random::Smooth {
        radius: 60.0,
        waves: [
            (0.0, 0.0),
            (0.0, 2.715_664_527_045_462),
            (0.013_124_574_485_872_785, 0.840_439_079_208_160_1),
        ],
        points: 645,
        cuts: vec![
            0.330_012_268_059_882_1,
            0.334_017_869_976_904_14,
            0.969_749_851_367_357_8,
            0.970_596_890_721_244_2,
            0.729_691_164_676_135_2,
        ],
        factors: vec![
            1.276_371_931_594_692_2,
            1.284_102_111_073_730_3,
            0.776_194_941_144_599_7,
            1.0,
            1.172_536_235_093_390_3,
            1.0,
            1.460_816_578_718_818_8,
            1.0,
        ],
        grain: Some(104.240_418_603_966_18),
        dart: None,
    };
    let (piece, counts, _) = shape.piece();
    let ratio = random::segment_ratio(&piece, &counts);
    assert!(ratio < 0.06, "{ratio}");
    let mut mesh = SimMesh::new();
    let done = mesh_piece(
        &random::input(&piece, &counts, shape.grain()),
        &mut MeshWorkspace::new(),
        &mut mesh,
    );
    assert!(matches!(done, Err(MeshError::Uneven { .. })), "{done:?}");
    assert!(mesh.rest.is_empty() && mesh.triangles.is_empty());
}

#[test]
fn the_same_bytes_whatever_the_buffers_held() {
    let apex = p(150.0, 120.0);
    let pieces = [
        blob(150.0, 0.15, 3.0, 400),
        darted(
            &[p(150.0, 0.0), p(154.0, 60.0), apex],
            &[apex, p(146.0, 60.0), p(150.0, 0.0)],
        ),
        rectangle(40.0, 700.0),
        blob(260.0, 0.1, 5.0, 900),
    ];
    let counts: Vec<Vec<u32>> = pieces
        .iter()
        .map(|piece| {
            let mut counts = own_counts(piece);
            if counts.len() == 7 {
                counts[5] = counts[4];
            }
            counts
        })
        .collect();
    let fresh: Vec<Vec<u8>> = pieces
        .iter()
        .zip(&counts)
        .map(|(piece, counts)| bytes(&meshed(&input(piece, counts))))
        .collect();
    let mut ws = MeshWorkspace::new();
    let mut mesh = SimMesh::new();
    for round in 0..3 {
        for k in [2, 0, 3, 1, 1, 0] {
            mesh_piece(&input(&pieces[k], &counts[k]), &mut ws, &mut mesh).expect("a mesh");
            assert_eq!(bytes(&mesh), fresh[k], "piece {k}, round {round}");
        }
    }
}

#[test]
fn the_count_of_a_stretch_on_its_own() {
    assert_eq!(segments(100.0, STEP_MM), 10);
    assert_eq!(segments(104.9, STEP_MM), 10);
    assert_eq!(segments(105.0, STEP_MM), 11);
    assert_eq!(segments(0.05, STEP_MM), 1);
    assert_eq!(segments(0.0, STEP_MM), 1);
    assert_eq!(segments(f64::NAN, STEP_MM), 1);
    assert_eq!(segments(100.0, 0.0), 1);
}

// ---------------------------------------------------------------------------
// Outlines drawn at random
// ---------------------------------------------------------------------------

mod random {
    use std::f64::consts::{PI, TAU};

    use glam::DVec2;
    use mou_pattern::outline::{CentreKind, PatternPiece};
    use mou_sim::mesh::{
        Diagonals, GRAIN_UP, MIN_SEGMENT_RATIO, MeshError, MeshInput, MeshWorkspace, SimMesh,
        mesh_piece, segments,
    };

    use super::STEP_MM;
    use proptest::prelude::*;

    use super::mesh_common::{
        Quality, along, bytes, check, check_places, length, lips, outline, quality,
    };
    use super::{p, real};

    /// A dart cut into a smooth outline from one of its points, towards its middle.
    #[derive(Debug, Clone)]
    pub struct Dart {
        /// Where along the outline, as a share of the turn.
        pub at: f64,
        /// How far in, as a share of the radius there.
        pub depth: f64,
        /// Closed at the mouth; otherwise its mouth is one segment of the outline wide.
        pub closed: bool,
        /// Half the width of the eye at its widest, mm, beyond the taper from the mouth.
        pub belly: f64,
        /// For a dart closed at the mouth: the share of its length it stays closed for.
        pub shut: f64,
        /// Segments of each lip.
        pub segments: usize,
    }

    /// A smooth closed outline around a point: a radius that waves gently, so that no
    /// corner is sharper than a garment has.
    #[derive(Debug, Clone)]
    pub struct Smooth {
        pub radius: f64,
        /// Amplitude and phase of the waves with 2, 3 and 4 lobes.
        pub waves: [(f64, f64); 3],
        pub points: usize,
        /// Where the stretches start, as shares of the turn; the first starts at 0.
        pub cuts: Vec<f64>,
        /// Per stretch, how many times the vertices of the step it gets.
        pub factors: Vec<f64>,
        /// The grain, degrees from upright; `None` for upright to the bit.
        pub grain: Option<f64>,
        pub dart: Option<Dart>,
    }

    pub fn dart() -> impl Strategy<Value = Dart> {
        (
            0.0..1.0_f64,
            0.3..0.6_f64,
            any::<bool>(),
            0.0..4.0_f64,
            0.0..0.6_f64,
            2..24_usize,
        )
            .prop_map(|(at, depth, closed, belly, shut, segments)| Dart {
                at,
                depth,
                closed,
                belly,
                shut,
                segments,
            })
    }

    pub fn smooth() -> impl Strategy<Value = Smooth> {
        (
            60.0..320.0_f64,
            prop::array::uniform3((0.0..0.06_f64, 0.0..TAU)),
            120..700_usize,
            prop::collection::vec(0.02..0.98_f64, 2..6),
            prop::collection::vec(prop_oneof![Just(1.0), 0.5..2.0_f64], 8),
            prop::option::of(-180.0..180.0_f64),
            prop::option::of(dart()),
        )
            .prop_map(
                |(radius, waves, points, cuts, factors, grain, dart)| Smooth {
                    radius,
                    waves,
                    points,
                    cuts,
                    factors,
                    grain,
                    dart,
                },
            )
    }

    impl Smooth {
        fn radius_at(&self, turn: f64) -> f64 {
            let wave: f64 = self
                .waves
                .iter()
                .zip([2.0, 3.0, 4.0])
                .map(|(&(amp, phase), lobes)| amp * (lobes * turn + phase).sin())
                .sum();
            self.radius * (1.0 + wave)
        }

        /// A point of the outline: counter-clockwise as seen on the table (y down).
        fn point(&self, k: usize) -> DVec2 {
            let turn = TAU * real(k) / real(self.points);
            let r = self.radius_at(turn);
            p(r * turn.cos(), -r * turn.sin()) + DVec2::splat(2.0 * self.radius)
        }

        /// The outline and the counts of its stretches; the stretch of the second lip of
        /// the dart, if there is one.
        pub fn piece(&self) -> (PatternPiece, Vec<u32>, Option<usize>) {
            let n = self.points;
            let index = |share: f64| {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let k = (share * real(n)) as usize;
                k.min(n - 1)
            };
            let mut cuts: Vec<usize> = self.cuts.iter().map(|&c| index(c).max(1)).collect();
            cuts.push(0);
            let dart = self.dart.as_ref().map(|d| (index(d.at).min(n - 2), d));
            if let Some((at, d)) = dart {
                cuts.push(at);
                if !d.closed {
                    cuts.push(at + 1);
                }
            }
            cuts.sort_unstable();
            cuts.dedup();

            let mut stretches: Vec<Vec<DVec2>> = Vec::new();
            let mut lip = None;
            for k in 0..n {
                let at_dart = dart.filter(|&(at, _)| at == k);
                if cuts.contains(&k) && at_dart.is_none() {
                    stretches.push(Vec::new());
                }
                if let Some((_, d)) = at_dart {
                    let mouth = [self.point(k), self.point(if d.closed { k } else { k + 1 })];
                    let (first, second) = self.lips(d, mouth);
                    lip = Some(stretches.len());
                    stretches.push(first);
                    stretches.push(second);
                    if d.closed {
                        // The outline goes on from the mouth, which is one point.
                        stretches.push(vec![mouth[0]]);
                    }
                    continue;
                }
                stretches
                    .last_mut()
                    .expect("the first cut is 0")
                    .push(self.point(k));
            }
            let mut piece = outline(&stretches);
            let mut counts: Vec<u32> = piece
                .edges
                .iter()
                .enumerate()
                .map(|(e, edge)| segments(edge.len_mm * self.factors[e % 8], STEP_MM))
                .collect();
            if let Some(first) = lip {
                lips(&mut piece, first, first + 1);
                counts[first + 1] = counts[first];
            }
            (piece, counts, lip.map(|first| first + 1))
        }

        /// The two lips of a dart from `mouth` (its two points, the same for a closed one):
        /// the first from the mouth to before the apex, the second from the apex to before
        /// the mouth. Point for point the same line, half the eye apart on either side.
        fn lips(&self, d: &Dart, mouth: [DVec2; 2]) -> (Vec<DVec2>, Vec<DVec2>) {
            let centre = DVec2::splat(2.0 * self.radius);
            let from = 0.5 * (mouth[0] + mouth[1]);
            let apex = from.lerp(centre, d.depth);
            // The outline runs along `across` at the mouth: the first lip is behind.
            let across = (from - centre).normalize().perp() * -1.0;
            let half_mouth = 0.5 * mouth[0].distance(mouth[1]);
            let half = |s: f64| {
                if d.closed {
                    let open = (s - d.shut) / (1.0 - d.shut);
                    if open > 0.0 {
                        d.belly * (PI * open).sin()
                    } else {
                        0.0
                    }
                } else {
                    half_mouth * (1.0 - s) + d.belly * (PI * s).sin()
                }
            };
            let mut first = vec![mouth[0]];
            let mut second = vec![apex];
            for j in 1..d.segments {
                let s = real(j) / real(d.segments);
                let (on, half) = (from.lerp(apex, s), half(s));
                // Closed: the same point, to the bit.
                first.push(if half > 0.0 { on - across * half } else { on });
                second.push(if half > 0.0 { on + across * half } else { on });
            }
            second[1..].reverse();
            (first, second)
        }

        pub fn grain(&self) -> DVec2 {
            self.grain.map_or(GRAIN_UP, |deg| {
                DVec2::from_angle(deg.to_radians()).rotate(GRAIN_UP)
            })
        }
    }

    /// The smallest ratio between two neighbouring segments of the border, resampled here
    /// on its own: vertex `k` of stretch `e` at `k / counts[e]` of its length. Nominal on the
    /// second lip of a dart, which the mesher carries over from the first.
    pub fn segment_ratio(piece: &PatternPiece, counts: &[u32]) -> f64 {
        let mut border = Vec::new();
        for (e, &n) in counts.iter().enumerate() {
            let line = piece.edge_points(e);
            let len = length(line);
            border.extend((0..n).map(|k| along(line, len * f64::from(k) / f64::from(n))));
        }
        let count = border.len();
        let seg = |k: usize| border[k].distance(border[(k + 1) % count]);
        (0..count)
            .map(|k| {
                let (a, b) = (seg(k), seg((k + 1) % count));
                a.min(b) / a.max(b)
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// Whether `done` is the refusal of an uneven border, and if so that the border is
    /// uneven: its ratio under [`MIN_SEGMENT_RATIO`], to within `slack` (relative). An
    /// even border refused as uneven fails the case.
    pub fn refused_uneven(
        done: Result<(), MeshError>,
        piece: &PatternPiece,
        counts: &[u32],
        slack: f64,
    ) -> Result<bool, TestCaseError> {
        if !matches!(done, Err(MeshError::Uneven { .. })) {
            return Ok(false);
        }
        let ratio = segment_ratio(piece, counts);
        prop_assert!(
            ratio < MIN_SEGMENT_RATIO * (1.0 + slack),
            "refused as uneven at a ratio of {}",
            ratio
        );
        Ok(true)
    }

    /// Meshes, checks what every mesh promises and that a workspace that has seen another
    /// piece gives the same bytes. `Ok(None)` if the border is uneven and refused.
    pub fn meshed_and_checked(
        input: &MeshInput<'_>,
        second_lip: Option<usize>,
        slack: f64,
        what: &str,
    ) -> Result<Option<(SimMesh, Quality)>, TestCaseError> {
        let mut mesh = SimMesh::new();
        let done = mesh_piece(input, &mut MeshWorkspace::new(), &mut mesh);
        if refused_uneven(done, input.piece, input.counts, slack)? {
            prop_assert!(mesh.rest.is_empty() && mesh.triangles.is_empty());
            return Ok(None);
        }
        prop_assert_eq!(done, Ok(()), "{}", what);
        // Meshed: every ratio of its own border at least the one of the domain.
        let border: usize = input.counts.iter().map(|&n| n as usize).sum();
        for k in 0..border {
            let seg = |k: usize| mesh.rest[k].distance(mesh.rest[(k + 1) % border]);
            let (a, b) = (seg(k), seg((k + 1) % border));
            prop_assert!(
                a.min(b) >= MIN_SEGMENT_RATIO * a.max(b),
                "{}: segment {}",
                what,
                k
            );
        }
        check(&mesh, input, what);
        check_places(&mesh, input, second_lip.as_slice(), what);

        let mut ws = MeshWorkspace::new();
        let mut again = SimMesh::new();
        let other = super::blob(90.0, 0.2, 3.0, 300);
        let counts = super::own_counts(&other);
        mesh_piece(&super::input(&other, &counts), &mut ws, &mut again).expect("a mesh");
        mesh_piece(input, &mut ws, &mut again).expect("a mesh");
        prop_assert!(bytes(&mesh) == bytes(&again), "{}: the buffers show", what);
        let q = quality(&mesh);
        Ok(Some((mesh, q)))
    }

    /// A polygon with corners at random around a point, each side a stretch.
    #[derive(Debug, Clone)]
    pub struct Rough {
        /// Angle (share of the turn) and radius of each corner.
        pub corners: Vec<(f64, f64)>,
        pub counts: Vec<u32>,
        pub step: f64,
        pub grain: f64,
        /// Coordinates rounded to whole millimetres: corners in line, points on a circle.
        pub whole: bool,
    }

    pub fn rough() -> impl Strategy<Value = Rough> {
        (
            prop::collection::vec((0.0..1.0_f64, 20.0..200.0_f64), 3..24),
            prop::collection::vec(1..14_u32, 24),
            prop_oneof![Just(10.0), Just(5.0), Just(25.0), 3.0..30.0_f64],
            -180.0..180.0_f64,
            any::<bool>(),
        )
            .prop_map(|(corners, counts, step, grain, whole)| Rough {
                corners,
                counts,
                step,
                grain,
                whole,
            })
    }

    impl Rough {
        /// The outline, or `None` if two corners are at the same angle, the polygon does
        /// not go round the point (three corners on one side of it) or two are one point.
        pub fn piece(&self) -> Option<PatternPiece> {
            let mut corners = self.corners.clone();
            corners.sort_by(|a, b| a.0.total_cmp(&b.0));
            let points: Vec<DVec2> = corners
                .iter()
                .map(|&(turn, r)| {
                    let q =
                        p(r * (TAU * turn).cos(), -r * (TAU * turn).sin()) + DVec2::splat(250.0);
                    if self.whole { q.round() } else { q }
                })
                .collect();
            let n = points.len();
            let centre = DVec2::splat(250.0);
            // Seen from the middle every side turns the same way, by less than half a turn.
            let round = (0..n).all(|k| {
                let (a, b) = (points[k] - centre, points[(k + 1) % n] - centre);
                a.perp_dot(b) < -1e-6
            });
            round.then(|| outline(&points.iter().map(|&q| vec![q]).collect::<Vec<_>>()))
        }
    }

    /// The right half of a smooth piece, its left side on the fold: the fold (stretch 0),
    /// then the rest in two stretches.
    pub fn half(shape: &Smooth) -> (PatternPiece, Vec<u32>, [Option<CentreKind>; 3]) {
        let n = shape.points.max(8);
        let fold_x = 2.0 * shape.radius;
        let at = |k: usize| {
            // From the bottom of the fold round the right side to its top.
            let turn = -0.5 * PI + PI * real(k) / real(n);
            let r = shape.radius_at(turn);
            let x = if k == 0 || k == n {
                0.0
            } else {
                r * turn.cos()
            };
            p(fold_x + x, 2.0 * shape.radius - r * turn.sin())
        };
        let piece = outline(&[
            vec![at(n)],
            (0..n / 2).map(at).collect(),
            (n / 2..n).map(at).collect(),
        ]);
        let counts = piece
            .edges
            .iter()
            .enumerate()
            .map(|(e, edge)| segments(edge.len_mm * shape.factors[e], STEP_MM))
            .collect();
        (piece, counts, [Some(CentreKind::Fold), None, None])
    }

    pub fn input<'a>(piece: &'a PatternPiece, counts: &'a [u32], grain: DVec2) -> MeshInput<'a> {
        MeshInput {
            piece,
            counts,
            centre: &[],
            grain,
            step_mm: STEP_MM,
            diagonals: Diagonals::Alternate,
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Smooth outlines with the counts of their stretches between half and twice those of
    /// the step, a grain that points anywhere, a dart open or closed: a mesh that keeps
    /// every promise, with 99% of its angles at 20 degrees or more.
    ///
    /// The domain is that of `mesh_piece`: every segment of the border at least
    /// `MIN_SEGMENT_RATIO` of the ones beside it. The cuts fall anywhere, so a stretch may
    /// be one point of the outline long (0.5 mm against segments of 10): such a border is
    /// refused as uneven, and the case checks that it is (to 5%: the second lip of a dart
    /// is resampled here only nominally). Below the ratio the share went over 1% (seed
    /// `01992162…` of `mesh.proptest-regressions`, `docs/plans/M4-note.md`).
    #[test]
    fn a_smooth_outline_is_meshed_well(shape in random::smooth()) {
        let (piece, counts, second_lip) = shape.piece();
        let input = random::input(&piece, &counts, shape.grain());
        let Some((mesh, q)) = random::meshed_and_checked(&input, second_lip, 0.05, "smooth")?
        else {
            return Ok(());
        };
        prop_assert!(q.under_20 <= 0.01, "{:?}", q);
        // Refinement adds little: the lattice has a vertex per 100 mm².
        let lattice = mesh.area() / (STEP_MM * STEP_MM);
        let border: u32 = counts.iter().sum();
        prop_assert!(real(mesh.rest.len()) <= 1.15 * lattice + 2.0 * f64::from(border), "{:?}", q);
    }

    /// Polygons with corners anywhere, as sharp as they come, sides in any number of
    /// segments, any step: every promise but the angles, or refused as uneven where a
    /// segment is under `MIN_SEGMENT_RATIO` of the next (the sides are straight: the ratio
    /// is checked to 1%).
    #[test]
    fn a_rough_outline_is_meshed(shape in random::rough()) {
        let Some(piece) = shape.piece() else {
            return Ok(());
        };
        let counts = &shape.counts[..piece.edges.len()];
        let grain = DVec2::from_angle(shape.grain.to_radians());
        let input = MeshInput {
            step_mm: shape.step,
            ..random::input(&piece, counts, if shape.whole { GRAIN_UP } else { grain })
        };
        random::meshed_and_checked(&input, None, 0.01, "rough")?;
    }

    /// Any closed line at all, most of which cross themselves: refused, or a mesh that keeps
    /// every promise. Never a panic, never a mesh of something that is not a piece.
    #[test]
    fn any_closed_line_is_meshed_or_refused(
        points in prop::collection::vec((0..40_i32, 0..40_i32), 3..12),
        counts in prop::collection::vec(1..5_u32, 12),
        scale in prop_oneof![Just(10.0), Just(2.5), 0.3..12.0_f64],
        step in prop_oneof![Just(10.0), 4.0..20.0_f64],
    ) {
        let stretches: Vec<Vec<DVec2>> = points
            .iter()
            .map(|&(x, y)| vec![p(f64::from(x), f64::from(y)) * scale])
            .collect();
        let piece = outline(&stretches);
        let counts = &counts[..piece.edges.len()];
        let input = MeshInput { step_mm: step, ..random::input(&piece, counts, GRAIN_UP) };
        let mut mesh = SimMesh::new();
        match mesh_piece(&input, &mut MeshWorkspace::new(), &mut mesh) {
            Ok(()) => {
                check(&mesh, &input, "any line");
                check_places(&mesh, &input, &[], "any line");
            }
            Err(MeshError::Malformed | MeshError::Crossing { .. }) => {
                prop_assert!(mesh.rest.is_empty() && mesh.triangles.is_empty());
            }
            done @ Err(MeshError::Uneven { .. }) => {
                prop_assert!(random::refused_uneven(done, &piece, counts, 0.01)?);
                prop_assert!(mesh.rest.is_empty() && mesh.triangles.is_empty());
            }
            Err(other) => prop_assert!(false, "{:?}", other),
        }
    }

    /// Half a smooth piece on the fold: the whole piece, each half the image of the other.
    #[test]
    fn a_piece_on_the_fold_is_its_two_halves(shape in random::smooth()) {
        let (piece, counts, centre) = random::half(&shape);
        let input = MeshInput {
            centre: &centre,
            ..random::input(&piece, &counts, GRAIN_UP)
        };
        let Some((mesh, q)) = random::meshed_and_checked(&input, None, 0.01, "half")? else {
            return Ok(());
        };
        prop_assert!(mesh.is_unfolded());
        let fold_x = 2.0 * shape.radius;
        for v in 0..mesh.rest.len() {
            let (q, image) = (mesh.rest[v], mesh.rest[mesh.mirror[v] as usize]);
            prop_assert!((image.x - (2.0 * fold_x - q.x)).abs() < 1e-9);
            prop_assert_eq!(image.y.to_bits(), q.y.to_bits());
            let on_fold = q.x.to_bits() == fold_x.to_bits();
            prop_assert!((mesh.mirror[v] as usize == v) == on_fold, "vertex {}", v);
        }
        prop_assert!(q.under_20 <= 0.01, "{:?}", q);
    }
}
