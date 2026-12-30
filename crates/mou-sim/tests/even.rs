//! Meshes that are mirror images of each other (`mou_sim::even`), on the rings of a flounce: the
//! ring in the middle is its own image, triangle by triangle, the first is that of the last, and
//! both are meshes of the outline they were asked for.

use std::collections::HashSet;

use glam::DVec2;
use mou_pattern::flounce::{FlounceInput, FlounceOrigin, FlouncePiece, flounce};
use mou_pattern::outline::PatternPiece;
use mou_sim::even::{EvenWorkspace, faces, mesh_even, write_image};
use mou_sim::mesh::{
    Diagonals, GRAIN_UP, MeshInput, MeshWorkspace, NO_EDGE, SimMesh, mesh_piece, segments,
};
use proptest::prelude::*;

const STEP_MM: f64 = 15.0;
/// Half a micron: what an `f32` keeps at a few metres.
const SAME_MM: f64 = 5e-4;

/// The outline of ring `k` and the segments of its edges, those of the outer edge even.
fn ring(rings: &FlouncePiece, k: usize) -> (PatternPiece, Vec<u32>) {
    let mut piece = PatternPiece::new();
    rings.outline(k, &mut piece);
    let mut counts: Vec<u32> = piece
        .edges
        .iter()
        .map(|e| segments(e.len_mm, STEP_MM))
        .collect();
    let n = counts.len();
    for (e, c) in counts.iter_mut().enumerate() {
        if e + 2 == n || (n.is_multiple_of(2) && 2 * e + 4 == n) {
            *c = c.next_multiple_of(2);
        }
    }
    (piece, counts)
}

/// The flounce of a line that is its own mirror image: stretches, half of them given; without a
/// `seam` in the middle the last of them goes across it. Its rings are joined as on the garment worn, at
/// the vertices of what they are sewn to: where the pattern joins them, one may have an edge of a
/// millimetre beside a seam, which the mesher refuses and no garment worn has.
fn even_line(half: &[f64], seam: bool, depth_mm: f64, fullness: f64) -> FlouncePiece {
    let mut line: Vec<f64> = half.iter().chain(half.iter().rev()).copied().collect();
    if !seam {
        let across = line.remove(half.len());
        line[half.len() - 1] += across;
    }
    let mut out = FlouncePiece::new();
    let input = FlounceInput {
        stretches_mm: &line,
        closed: true,
        tapered: [false; 2],
        depth_mm,
        fullness,
        sheet_mm: DVec2::new(800.0, 1100.0),
    };
    flounce(&input, &mut out).expect("a flounce");
    let mut joints = Vec::new();
    for part in out.parts().iter().skip(1) {
        let (mut start, mut stretch) = (0.0, 0);
        while stretch + 1 < line.len() && part.from_mm >= start + line[stretch] {
            start += line[stretch];
            stretch += 1;
        }
        let own = line[stretch];
        let count = f64::from(segments(own, STEP_MM));
        joints.push(FlounceOrigin {
            stretch: u32::try_from(stretch).expect("a few stretches"),
            along_mm: own * ((part.from_mm - start) / own * count).round() / count,
        });
    }
    let mut worn = FlouncePiece::new();
    out.joined_at(&joints, &mut worn);
    worn
}

fn input<'a>(piece: &'a PatternPiece, counts: &'a [u32]) -> MeshInput<'a> {
    MeshInput {
        piece,
        counts,
        centre: &[],
        grain: GRAIN_UP,
        step_mm: STEP_MM,
        diagonals: Diagonals::Same,
    }
}

/// The tables of `mesh` are those of the outline: every stretch with its vertices in place and in
/// order, the triangles all the right way round and of the area of the border.
fn is_a_mesh_of(mesh: &SimMesh, piece: &PatternPiece, counts: &[u32]) {
    let mut plain = SimMesh::new();
    mesh_piece(&input(piece, counts), &mut MeshWorkspace::new(), &mut plain).expect("a mesh");
    assert_eq!((mesh.edges, mesh.is_unfolded()), (plain.edges, false));
    assert_eq!(mesh.mirrored_from as usize, mesh.rest.len());
    assert_eq!(mesh.first_half as usize, mesh.triangles.len());
    for e in 0..counts.len() {
        let (own, asked) = (mesh.edge(e), plain.edge(e));
        assert_eq!(own.len(), asked.len(), "edge {e}");
        for (k, (&v, &w)) in own.iter().zip(asked).enumerate() {
            let (v, w) = (v as usize, w as usize);
            assert!(
                mesh.rest[v].distance(plain.rest[w]) < 2e-3,
                "edge {e}, vertex {k}"
            );
            assert!(
                mesh.fabric[v].distance(plain.fabric[w]) < 2e-3,
                "edge {e}, vertex {k}"
            );
            if k + 1 < own.len() {
                assert_eq!(mesh.vertex_edge[v], plain.vertex_edge[w]);
                assert!((mesh.vertex_frac[v] - plain.vertex_frac[w]).abs() < 1e-12);
            }
        }
    }
    let border = |m: &SimMesh| m.vertex_edge.iter().filter(|&&e| e != NO_EDGE).count();
    assert_eq!(border(mesh), border(&plain));
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|v| mesh.fabric[v as usize]);
        assert!((b - a).perp_dot(c - a) > 0.0);
    }
    assert!((mesh.area() - plain.area()).abs() < 1e-5 * plain.area());
}

/// How many triangles of `a` have none of `b` at their image. The vertices are matched by how near they
/// are, not by rounding them: one half way between two roundings would be lost.
fn without_image(a: &SimMesh, b: &SimMesh, wide: f64) -> usize {
    let image = |p: &DVec2| {
        let to = DVec2::new(wide - p.x, p.y);
        b.rest.iter().position(|q| to.distance(*q) < SAME_MM)
    };
    let images: Vec<Option<usize>> = a.rest.iter().map(image).collect();
    let name = |mut t: [Option<usize>; 3]| {
        t.sort_unstable();
        t
    };
    let own = |t: &[u32; 3]| name(t.map(|v| Some(v as usize)));
    let all: HashSet<_> = b.triangles.iter().map(own).collect();
    let there = |t: &&[u32; 3]| all.contains(&name(t.map(|v| images[v as usize])));
    a.triangles.len() - a.triangles.iter().filter(there).count()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_rings_of_an_even_line_face_each_other(
        half in prop::collection::vec(100.0_f64..400.0, 1..4),
        seam: bool,
        depth_mm in 50.0_f64..150.0,
        fullness in 1.5_f64..3.0,
    ) {
        let rings = even_line(&half, seam, depth_mm, fullness);
        let n = rings.parts().len();
        let (mut ws, mut even) = (MeshWorkspace::new(), EvenWorkspace::default());
        for k in 0..n.div_ceil(2) {
            let (piece, counts) = ring(&rings, k);
            let (other, theirs) = ring(&rings, n - 1 - k);
            let first = counts.len() - 4;
            // A joint half way between two vertices goes to one of them, on one side only.
            prop_assume!(faces((&piece, &counts), (&other, &theirs), first));
            let mut mesh = SimMesh::new();
            if n - 1 - k == k {
                prop_assert!(mesh_even(&input(&piece, &counts), first, &mut ws, &mut even, &mut mesh).expect("a mesh"));
                is_a_mesh_of(&mesh, &piece, &counts);
                let from = mesh.image_from as usize;
                prop_assert_eq!(2 * from, mesh.triangles.len());
                let wide = piece.size().x;
                for t in 0..from {
                    let at = |t: usize| mesh.triangles[t].map(|v| mesh.rest[v as usize]);
                    let ([a, b, c], [p, q, r]) = (at(t), at(from + t));
                    for (a, p) in [(a, p), (b, r), (c, q)] {
                        prop_assert!(DVec2::new(wide - a.x, a.y).distance(p) < SAME_MM);
                    }
                }
            } else {
                mesh_piece(&input(&piece, &counts), &mut ws, &mut mesh).expect("a mesh");
                let mut image = SimMesh::new();
                write_image(&mesh, &piece, first, &mut image);
                is_a_mesh_of(&image, &other, &theirs);
                prop_assert_eq!(without_image(&mesh, &image, piece.size().x), 0);
            }
        }
    }
}

#[test]
fn a_ring_that_is_not_even_is_left_to_the_mesher() {
    let (mut ws, mut even) = (MeshWorkspace::new(), EvenWorkspace::default());
    let rings = even_line(&[200.0], true, 80.0, 2.0);
    let (piece, mut counts) = ring(&rings, rings.parts().len() / 2);
    let first = counts.len() - 4;
    let mut mesh = SimMesh::new();
    let at = counts.len() - 2;
    counts[at] += 1;
    // No vertex on the middle of the outer edge.
    assert_eq!(
        mesh_even(
            &input(&piece, &counts),
            first,
            &mut ws,
            &mut even,
            &mut mesh
        ),
        Ok(false)
    );
    assert_eq!(mesh.triangles, [[0; 3]; 0]);
    assert!(!faces((&piece, &counts), (&piece, &counts[1..]), first));
    assert!(!faces((&PatternPiece::new(), &[]), (&piece, &counts), 0));
}

#[test]
fn a_plain_mesh_of_a_ring_has_triangles_without_an_image() {
    let rings = even_line(&[600.0], false, 80.0, 2.0);
    let k = rings.parts().len() / 2;
    let (piece, counts) = ring(&rings, k);
    let mut mesh = SimMesh::new();
    mesh_piece(
        &input(&piece, &counts),
        &mut MeshWorkspace::new(),
        &mut mesh,
    )
    .expect("a mesh");
    assert!(without_image(&mesh, &mesh, piece.size().x) > mesh.triangles.len() / 10);
}
