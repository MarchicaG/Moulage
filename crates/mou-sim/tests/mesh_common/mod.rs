//! What the tests of the mesh of a piece share (M4-T01): outlines made by hand, and the
//! invariants every mesh must keep.

use std::collections::BTreeMap;

use glam::DVec2;
use mou_pattern::outline::{PatternEdge, PatternPiece};
use mou_pattern::piece::RimKind;
use mou_sim::mesh::{MeshInput, NO_EDGE, SimMesh};

/// The area of the mesh against that of its border, relative.
pub const AREA_TOL: f64 = 1e-6;
/// A vertex of the border against its place on the outline, mm.
pub const PLACE_TOL_MM: f64 = 1e-9;

/// An outline from the points of its stretches: each stretch from its first point to the one
/// before the first of the next; the last one closes on the first. Counter-clockwise as seen
/// on the table (y down). Every stretch is free, on its own arc.
pub fn outline(stretches: &[Vec<DVec2>]) -> PatternPiece {
    let mut piece = PatternPiece::new();
    for (e, stretch) in stretches.iter().enumerate() {
        let start = piece.points.len();
        piece.points.extend_from_slice(stretch);
        piece.edges.push(PatternEdge {
            arc: u32::try_from(e).expect("few stretches"),
            curve: 0,
            kind: RimKind::Free,
            line: u32::try_from(start).expect("few points")
                ..u32::try_from(start + stretch.len() + 1).expect("few points"),
            len_mm: 0.0,
        });
    }
    let first = piece.points[0];
    piece.points.push(first);
    for e in 0..piece.edges.len() {
        piece.edges[e].len_mm = length(piece.edge_points(e));
    }
    let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    for &p in &piece.points {
        low = low.min(p);
        high = high.max(p);
    }
    piece.bbox = [low, high];
    piece
}

/// Makes stretches `a` and `b` the two lips of a dart.
pub fn lips(piece: &mut PatternPiece, a: usize, b: usize) {
    let arc = piece.edges[a].arc;
    for e in [a, b] {
        piece.edges[e].kind = RimKind::Dart;
        piece.edges[e].arc = arc;
    }
}

pub fn length(line: &[DVec2]) -> f64 {
    line.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The point at the length `at` along `line`.
pub fn along(line: &[DVec2], at: f64) -> DVec2 {
    let mut left = at;
    for w in line.windows(2) {
        let len = w[0].distance(w[1]);
        if left <= len && len > 0.0 {
            return w[0].lerp(w[1], left / len);
        }
        left -= len;
    }
    *line.last().expect("a line")
}

/// What a mesh measures.
#[derive(Debug, Clone, Copy, Default)]
pub struct Quality {
    pub vertices: usize,
    pub triangles: usize,
    /// Smallest angle, degrees.
    pub min_deg: f64,
    /// Share of the angles under 20 degrees.
    pub under_20: f64,
    /// Share of the angles under 30 degrees.
    pub under_30: f64,
    /// Shortest and longest side, mm.
    pub short_mm: f64,
    pub long_mm: f64,
}

pub fn quality(mesh: &SimMesh) -> Quality {
    let mut quality = Quality {
        vertices: mesh.rest.len(),
        triangles: mesh.triangles.len(),
        min_deg: 180.0,
        short_mm: f64::INFINITY,
        ..Quality::default()
    };
    let (mut under_20, mut under_30) = (0_u32, 0_u32);
    for t in &mesh.triangles {
        let corners = t.map(|v| mesh.rest[v as usize]);
        for k in 0..3 {
            let (a, b, c) = (corners[k], corners[(k + 1) % 3], corners[(k + 2) % 3]);
            let deg = (b - a).angle_to(c - a).abs().to_degrees();
            quality.min_deg = quality.min_deg.min(deg);
            under_20 += u32::from(deg < 20.0);
            under_30 += u32::from(deg < 30.0);
            quality.short_mm = quality.short_mm.min(a.distance(b));
            quality.long_mm = quality.long_mm.max(a.distance(b));
        }
    }
    let angles = f64::from(u32::try_from(3 * mesh.triangles.len()).expect("few triangles"));
    quality.under_20 = f64::from(under_20) / angles;
    quality.under_30 = f64::from(under_30) / angles;
    quality
}

/// Twice the signed area of the closed line through `ring`.
fn shoelace(ring: &[DVec2]) -> f64 {
    (0..ring.len())
        .map(|k| ring[k].perp_dot(ring[(k + 1) % ring.len()]))
        .sum()
}

/// Checks everything a mesh promises whatever the piece, and panics with `what` otherwise:
///
/// - sizes of the tables, indices in range, every vertex in a triangle;
/// - no triangle flipped or flat, on the table and in the cloth;
/// - a surface: no side used twice the same way round;
/// - every stretch with `counts[e] + 1` vertices, the next starting where it ends;
/// - the sides used once are the segments of the border and nothing else (of the two halves
///   less the fold, for a piece on the fold);
/// - the area of the triangles is the area inside the border.
///
/// Returns the vertices of the border of the traced half in order.
#[allow(clippy::too_many_lines)]
pub fn check(mesh: &SimMesh, input: &MeshInput<'_>, what: &str) -> Vec<u32> {
    let n = mesh.rest.len();
    assert_eq!(mesh.fabric.len(), n, "{what}: fabric");
    assert_eq!(mesh.vertex_edge.len(), n, "{what}: vertex_edge");
    assert_eq!(mesh.vertex_frac.len(), n, "{what}: vertex_frac");
    let edges = input.piece.edges.len();
    assert_eq!(mesh.edges as usize, edges, "{what}: edges");
    let folded = mesh.is_unfolded();
    assert_eq!(
        mesh.edge_at.len(),
        if folded { 2 * edges + 1 } else { edges + 1 },
        "{what}: edge_at"
    );
    if folded {
        assert_eq!(mesh.mirror.len(), n, "{what}: mirror");
        assert_eq!(
            mesh.triangles.len(),
            2 * mesh.first_half as usize,
            "{what}: halves"
        );
    } else {
        assert_eq!(mesh.mirrored_from as usize, n, "{what}: mirrored_from");
        assert_eq!(
            mesh.first_half as usize,
            mesh.triangles.len(),
            "{what}: first_half"
        );
    }

    // Triangles.
    let mut used = vec![false; n];
    let mut sides: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    let mut area = 0.0;
    for (t, tri) in mesh.triangles.iter().enumerate() {
        for &v in tri {
            assert!(
                (v as usize) < n,
                "{what}: triangle {t} has vertex {v} of {n}"
            );
            used[v as usize] = true;
        }
        let [a, b, c] = tri.map(|v| mesh.rest[v as usize]);
        let on_table = orient(a, b, c);
        assert!(
            on_table < 0.0,
            "{what}: triangle {t} is flipped or flat on the table"
        );
        let [a, b, c] = tri.map(|v| mesh.fabric[v as usize]);
        assert!(
            orient(a, b, c) > 0.0,
            "{what}: triangle {t} is flipped or flat in the cloth"
        );
        area += 0.5 * (b - a).perp_dot(c - a);
        for k in 0..3 {
            let side = (tri[k], tri[(k + 1) % 3]);
            assert_ne!(side.0, side.1, "{what}: triangle {t} has a vertex twice");
            let count = sides.entry(side).or_insert(0);
            *count += 1;
            assert_eq!(
                *count, 1,
                "{what}: side {side:?} is used twice the same way"
            );
        }
    }
    assert!(
        used.iter().all(|&u| u),
        "{what}: a vertex is in no triangle"
    );
    assert!((mesh.area() - area).abs() <= 1e-9 * area, "{what}: area()");

    // Stretches.
    let mut ring: Vec<u32> = Vec::new();
    for e in 0..edges {
        let line = mesh.edge(e);
        let count = input.counts[e] as usize;
        assert_eq!(line.len(), count + 1, "{what}: vertices of stretch {e}");
        let next = mesh.edge((e + 1) % edges);
        assert_eq!(
            line[count], next[0],
            "{what}: stretch {e} does not end on the next"
        );
        for (k, &v) in line.iter().enumerate().take(count) {
            assert_eq!(
                mesh.vertex_edge[v as usize] as usize, e,
                "{what}: vertex_edge"
            );
            let frac = mesh.vertex_frac[v as usize];
            let want = f64::from(u32::try_from(k).expect("few")) / f64::from(input.counts[e]);
            assert!((frac - want).abs() < 1e-15, "{what}: vertex_frac");
        }
        ring.extend_from_slice(&line[..count]);
        if folded {
            let image = mesh.mirrored_edge(e);
            assert_eq!(image.len(), count + 1, "{what}: mirrored stretch {e}");
            for (&v, &w) in line.iter().zip(image) {
                assert_eq!(mesh.mirror[v as usize], w, "{what}: mirrored_edge");
                assert_eq!(
                    mesh.mirror[w as usize], v,
                    "{what}: mirror is not an involution"
                );
            }
        }
    }
    for v in 0..n {
        let on_border = mesh.vertex_edge[v] != NO_EDGE;
        let origin = if folded {
            (mesh.mirror[v] as usize).min(v)
        } else {
            v
        };
        assert_eq!(
            on_border,
            origin < ring.len(),
            "{what}: vertex {v} border flag"
        );
    }

    // The sides used once: the border.
    let mut free: Vec<(u32, u32)> = sides
        .keys()
        .filter(|&&(a, b)| !sides.contains_key(&(b, a)))
        .copied()
        .collect();
    free.sort_unstable();
    let on_fold = |v: u32| folded && mesh.mirror[v as usize] == v;
    let mut want: Vec<(u32, u32)> = Vec::new();
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        if on_fold(a) && on_fold(b) && is_fold_segment(mesh, input, a, b) {
            continue;
        }
        want.push((a, b));
        if folded {
            want.push((mesh.mirror[b as usize], mesh.mirror[a as usize]));
        }
    }
    want.sort_unstable();
    assert_eq!(
        free, want,
        "{what}: the border of the mesh is not the border asked"
    );

    // Area: the polygon of the border of the half, twice for a piece on the fold.
    let half: Vec<DVec2> = ring.iter().map(|&v| mesh.rest[v as usize]).collect();
    let inside = -0.5 * shoelace(&half) * if folded { 2.0 } else { 1.0 };
    assert!(
        (area - inside).abs() <= AREA_TOL * inside,
        "{what}: area of the triangles {area} against {inside} inside the border"
    );
    ring
}

/// Whether the segment between two vertices on the fold is a segment of a stretch on the
/// fold (and not, say, the mouth of a dart cut in from the fold).
fn is_fold_segment(mesh: &SimMesh, input: &MeshInput<'_>, a: u32, b: u32) -> bool {
    use mou_pattern::outline::CentreKind;
    input.centre.iter().enumerate().any(|(e, kind)| {
        *kind == Some(CentreKind::Fold) && mesh.edge(e).windows(2).any(|w| w == [a, b])
    })
}

/// Twice the signed area of a triangle. Not the exact predicate: a triangle so thin that
/// the rounding decides its sign is flat for what the mesh promises.
fn orient(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    (b - a).perp_dot(c - a)
}

/// Every vertex of the border is where its fraction of its stretch is on the outline (for
/// the stretches that are not the second lip of a dart: `skip`).
pub fn check_places(mesh: &SimMesh, input: &MeshInput<'_>, skip: &[usize], what: &str) {
    for e in 0..input.piece.edges.len() {
        if skip.contains(&e) {
            continue;
        }
        let line = input.piece.edge_points(e);
        let len = length(line);
        let n = input.counts[e];
        for (k, &v) in mesh.edge(e).iter().enumerate() {
            let at = len * f64::from(u32::try_from(k).expect("few")) / f64::from(n);
            let want = along(line, at);
            let got = mesh.rest[v as usize];
            assert!(
                got.distance(want) <= PLACE_TOL_MM,
                "{what}: vertex {k} of stretch {e} is {} mm from its place",
                got.distance(want)
            );
        }
    }
}

/// The mesh as bytes, to compare two runs.
pub fn bytes(mesh: &SimMesh) -> Vec<u8> {
    let mut out = Vec::new();
    for p in mesh.rest.iter().chain(&mesh.fabric) {
        out.extend_from_slice(&p.x.to_bits().to_le_bytes());
        out.extend_from_slice(&p.y.to_bits().to_le_bytes());
    }
    for f in &mesh.vertex_frac {
        out.extend_from_slice(&f.to_bits().to_le_bytes());
    }
    let words = mesh
        .triangles
        .iter()
        .flatten()
        .chain(&mesh.vertex_edge)
        .chain(&mesh.edge_at)
        .chain(&mesh.edge_vertices)
        .chain(&mesh.mirror)
        .chain([&mesh.edges, &mesh.mirrored_from, &mesh.first_half]);
    for w in words {
        out.extend_from_slice(&w.to_le_bytes());
    }
    out
}

/// The mirrored copy of a mesh: the same tables, `x` and the weft negated, and every triangle
/// again counter-clockwise from the right side.
pub fn check_copy(mesh: &SimMesh, copy: &SimMesh, what: &str) {
    assert_eq!(
        copy.rest.len(),
        mesh.rest.len(),
        "{what}: vertices of the copy"
    );
    for v in 0..mesh.rest.len() {
        assert_eq!(
            copy.rest[v],
            DVec2::new(-mesh.rest[v].x, mesh.rest[v].y),
            "{what}: rest"
        );
        assert_eq!(
            copy.fabric[v],
            DVec2::new(-mesh.fabric[v].x, mesh.fabric[v].y),
            "{what}: fabric"
        );
    }
    assert_eq!(
        copy.triangles.len(),
        mesh.triangles.len(),
        "{what}: triangles of the copy"
    );
    for (t, (tri, of)) in copy.triangles.iter().zip(&mesh.triangles).enumerate() {
        assert_eq!(
            *tri,
            [of[0], of[2], of[1]],
            "{what}: triangle {t} of the copy"
        );
        let [a, b, c] = tri.map(|v| copy.rest[v as usize]);
        assert!(
            orient(a, b, c) < 0.0,
            "{what}: triangle {t} of the copy on the table"
        );
        let [a, b, c] = tri.map(|v| copy.fabric[v as usize]);
        assert!(
            orient(a, b, c) > 0.0,
            "{what}: triangle {t} of the copy in the cloth"
        );
    }
    assert_eq!(
        (
            &copy.vertex_edge,
            &copy.vertex_frac,
            &copy.edge_at,
            &copy.edge_vertices
        ),
        (
            &mesh.vertex_edge,
            &mesh.vertex_frac,
            &mesh.edge_at,
            &mesh.edge_vertices
        ),
        "{what}: tables of the copy"
    );
    assert_eq!(
        (
            &copy.mirror,
            copy.edges,
            copy.mirrored_from,
            copy.first_half
        ),
        (
            &mesh.mirror,
            mesh.edges,
            mesh.mirrored_from,
            mesh.first_half
        ),
        "{what}: halves of the copy"
    );
    assert!(
        (copy.area() - mesh.area()).abs() <= 1e-9 * mesh.area(),
        "{what}: area of the copy"
    );
}
