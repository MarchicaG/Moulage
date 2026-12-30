//! What the tests of the seam pairs share (M4-T02): the invariants every sewing must keep,
//! checked against the meshes and the outlines without going through `sew` again.

use std::collections::BTreeSet;

use glam::DVec2;
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::piece::RimKind;
use mou_pattern::seams::{Seam, SeamKind};
use mou_sim::mesh::SimMesh;
use mou_sim::sew::{CORD, NO_COPY, OPEN, SewPiece, Sewing};

/// Two vertices sewn together against the same fraction of their two sides.
pub const FRACTION_TOL: f64 = 1e-9;
/// A vertex of the border against its place on the outline, mm.
pub const PLACE_TOL_MM: f64 = 1e-9;

fn length(line: &[DVec2]) -> f64 {
    line.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The point at the length `at` along `line`.
fn along(line: &[DVec2], at: f64) -> DVec2 {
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

/// Whether stretch `e` is the second lip of a dart: sampled on the points of the first, its
/// fractions are nominal (`mou_sim::mesh`, "Border").
fn second_lip(outline: &PatternPiece, e: usize) -> bool {
    let edge = &outline.edges[e];
    edge.kind == RimKind::Dart
        && outline.edges[..e]
            .iter()
            .any(|o| o.kind == RimKind::Dart && o.arc == edge.arc)
}

/// The rest positions of the garment on the table, in the numbering of `sewing`: each piece,
/// then its mirrored copy.
pub fn garment_rest(meshes: &[SimMesh], sewing: &Sewing) -> Vec<DVec2> {
    let mut rest = vec![DVec2::NAN; sewing.vertices as usize];
    let mut copy = SimMesh::new();
    for (p, mesh) in meshes.iter().enumerate() {
        let first = sewing.piece_first[p] as usize;
        rest[first..first + mesh.rest.len()].copy_from_slice(&mesh.rest);
        if sewing.copy_first[p] != NO_COPY {
            mesh.write_mirrored(&mut copy);
            let first = sewing.copy_first[p] as usize;
            rest[first..first + copy.rest.len()].copy_from_slice(&copy.rest);
        }
    }
    assert!(rest.iter().all(|p| p.is_finite()), "a vertex of no piece");
    rest
}

/// What a sewing measures.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Sewn {
    pub pairs: usize,
    pub cords: usize,
    /// Pairs that close an open centre.
    pub open: usize,
    /// Vertices in two pairs or more: the corners where seams meet.
    pub corners: usize,
    /// The most pairs a vertex is in.
    pub most: usize,
    /// The widest difference between the fractions of two vertices sewn together.
    pub fraction_off: f64,
    /// The longest and the shortest segment of a sewn side, mm.
    pub longest_mm: f64,
    pub shortest_mm: f64,
}

/// Checks the sewing of a garment whose every side has its partner (`unpaired` and `unsewn`
/// empty):
///
/// - the numbering: each piece, then its copy, no gap;
/// - the pairs are sorted, each two vertices once, never a vertex with itself; pairs first,
///   cords after; `rest1` is 0 on the pairs;
/// - for every seam, vertex `k` of side 0 and vertex `n − k` of side 1 (`k` on a twin) are a
///   pair, on the piece and on its copy, and the two are at the same fraction of the two
///   sides, measured on the outline (not on the second lip of a dart);
/// - a vertex inside a sewn edge (seam or open centre) is in exactly one pair; one at its end
///   in one at least, unless the two sides share it (the apex of a dart);
/// - no vertex that is not on a sewn edge is in a pair.
#[allow(clippy::too_many_lines, clippy::many_single_char_names)]
pub fn check_sewing(
    pieces: &[SewPiece<'_>],
    meshes: &[SimMesh],
    seams: &[Seam],
    sewing: &Sewing,
    what: &str,
) -> Sewn {
    assert_eq!(
        sewing.unsewn.len(),
        0,
        "{what}: seams not sewn {:?}",
        sewing.unsewn
    );
    assert_eq!(sewing.unpaired, 0, "{what}: sides without a partner");

    // The numbering.
    let mut at = 0_u32;
    for (p, piece) in pieces.iter().enumerate() {
        let n = u32::try_from(meshes[p].rest.len()).expect("few vertices");
        assert_eq!(sewing.piece_first[p], at, "{what}: piece {p} starts");
        at += n;
        if piece.copy {
            assert_eq!(sewing.copy_first[p], at, "{what}: the copy of {p} starts");
            at += n;
        } else {
            assert_eq!(sewing.copy_first[p], NO_COPY, "{what}: {p} has no copy");
        }
    }
    assert_eq!(sewing.vertices, at, "{what}: vertices");

    // The links.
    assert_eq!(sewing.links.len(), sewing.source.len(), "{what}: sources");
    let pairs = sewing.pair_links();
    let mut degree = vec![0_usize; at as usize];
    let mut m = Sewn {
        pairs: pairs.len(),
        cords: sewing.cord_links().len(),
        shortest_mm: f64::INFINITY,
        ..Sewn::default()
    };
    for (i, link) in pairs.iter().enumerate() {
        assert!(
            link.a < link.b && link.b < at,
            "{what}: pair {i} is {link:?}"
        );
        assert!(link.rest1 == 0.0, "{what}: pair {i} does not close");
        assert_ne!(sewing.source[i], CORD, "{what}: pair {i} is a cord");
        if i > 0 {
            let before = pairs[i - 1];
            assert!(
                (before.a, before.b) < (link.a, link.b),
                "{what}: pairs {} and {i} out of order or twice",
                i - 1
            );
        }
        degree[link.a as usize] += 1;
        degree[link.b as usize] += 1;
        m.open += usize::from(sewing.source[i] == OPEN);
    }
    for (i, link) in sewing.cord_links().iter().enumerate() {
        assert!(
            link.a < link.b && link.b < at,
            "{what}: cord {i} is {link:?}"
        );
        assert!(
            link.rest1 > 0.0 && link.rest1 < link.rest0,
            "{what}: cord {i} does not shorten: {link:?}"
        );
        assert_eq!(sewing.source[pairs.len() + i], CORD, "{what}: cord {i}");
    }
    let has = |a: u32, b: u32| {
        pairs
            .binary_search_by(|l| (l.a, l.b).cmp(&(a.min(b), a.max(b))))
            .is_ok()
    };

    // The times a piece is in the garment: (first vertex, mirrored half).
    let instances = |p: usize| -> Vec<(u32, bool)> {
        let mut all = vec![(sewing.piece_first[p], false)];
        if meshes[p].is_unfolded() {
            all.push((sewing.piece_first[p], true));
        }
        if pieces[p].copy {
            all.push((sewing.copy_first[p], false));
            if meshes[p].is_unfolded() {
                all.push((sewing.copy_first[p], true));
            }
        }
        all
    };
    let edge = |p: usize, half: bool, e: usize| -> &[u32] {
        if half {
            meshes[p].mirrored_edge(e)
        } else {
            meshes[p].edge(e)
        }
    };

    // Seam by seam: the pairs are there, at the same fraction.
    let mut sewn_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
    // Ends of sewn edges the two sides share, as (piece, vertex of the mesh).
    let mut shared: BTreeSet<(usize, u32)> = BTreeSet::new();
    for (s, seam) in seams.iter().enumerate() {
        let [a, b] = seam.sides;
        let (pa, pb) = (a.piece as usize, b.piece as usize);
        let (ea, eb) = (a.edge as usize, b.edge as usize);
        sewn_edges.insert((pa, ea));
        sewn_edges.insert((pb, eb));
        let n = meshes[pa].edge(ea).len() - 1;
        assert!(n >= 1, "{what}: seam {s} has no segment");
        assert_eq!(
            meshes[pb].edge(eb).len(),
            n + 1,
            "{what}: seam {s}: counts differ"
        );
        let flip = !b.twin && (seam.kind == SeamKind::Dart || a.reversed != b.reversed);
        let other = |k: usize| if flip { n - k } else { k };

        // The fractions, on the outlines: each vertex is where `k / n` of its stretch is,
        // and the two fractions from the start of the seam are the same.
        for k in 0..=n {
            #[allow(clippy::cast_precision_loss)]
            let (fa, fb) = (k as f64 / n as f64, other(k) as f64 / n as f64);
            for (p, e, f, v) in [
                (pa, ea, fa, meshes[pa].edge(ea)[k]),
                (pb, eb, fb, meshes[pb].edge(eb)[other(k)]),
            ] {
                let outline = pieces[p].outline;
                if second_lip(outline, e) {
                    continue;
                }
                let line = outline.edge_points(e);
                let place = along(line, f * length(line));
                let off = place.distance(meshes[p].rest[v as usize]);
                assert!(
                    off <= PLACE_TOL_MM,
                    "{what}: seam {s}, vertex {k} of piece {p} edge {e} is {off:e} mm off"
                );
            }
            let from_start = if flip { 1.0 - fb } else { fb };
            m.fraction_off = m.fraction_off.max((fa - from_start).abs());
        }
        assert!(
            m.fraction_off <= FRACTION_TOL,
            "{what}: seam {s}: fractions differ by {:e}",
            m.fraction_off
        );
        for (p, e) in [(pa, ea), (pb, eb)] {
            let step = pieces[p].outline.edges[e].len_mm / {
                #[allow(clippy::cast_precision_loss)]
                let n = n as f64;
                n
            };
            m.longest_mm = m.longest_mm.max(step);
            m.shortest_mm = m.shortest_mm.min(step);
        }

        // The pairs: on every instance of side 0, with the instance it is sewn to.
        let partners: Vec<((u32, bool), (u32, bool))> = if b.twin {
            let all = instances(pa);
            if pieces[pa].copy {
                all.iter()
                    .filter(|i| i.0 == sewing.piece_first[pa])
                    .map(|&i| (i, (sewing.copy_first[pa], i.1)))
                    .collect()
            } else {
                assert!(
                    meshes[pa].is_unfolded(),
                    "{what}: seam {s}: a twin of nothing"
                );
                vec![(all[0], all[1])]
            }
        } else if pa == pb {
            instances(pa).into_iter().map(|i| (i, i)).collect()
        } else {
            // Like to like: traced with traced, mirrored with mirrored.
            let mirrored = |p: usize, i: (u32, bool)| (i.0 != sewing.piece_first[p]) != i.1;
            let (of_a, of_b) = (instances(pa), instances(pb));
            let mut all = Vec::new();
            for side in [false, true] {
                let la: Vec<_> = of_a.iter().filter(|&&i| mirrored(pa, i) == side).collect();
                let lb: Vec<_> = of_b.iter().filter(|&&i| mirrored(pb, i) == side).collect();
                assert_eq!(la.len(), lb.len(), "{what}: seam {s}: a side alone");
                all.extend(la.into_iter().copied().zip(lb.into_iter().copied()));
            }
            all
        };
        for (ia, ib) in partners {
            let (va, vb) = (edge(pa, ia.1, ea), edge(pb, ib.1, eb));
            for k in 0..=n {
                let (x, y) = (ia.0 + va[k], ib.0 + vb[other(k)]);
                if x == y {
                    assert!(pa == pb, "{what}: seam {s}: two pieces share vertex {x}");
                    shared.insert((pa, va[k]));
                    if ia.1 {
                        // On the mirrored half the vertex is the image.
                        shared.insert((pa, meshes[pa].mirror[va[k] as usize]));
                    }
                } else {
                    assert!(has(x, y), "{what}: seam {s}: vertices {x} and {y} not sewn");
                }
            }
        }
    }

    // The open centres.
    for (p, piece) in pieces.iter().enumerate() {
        for (e, kind) in piece.centre.iter().enumerate() {
            if *kind != Some(CentreKind::Open) || sewn_edges.contains(&(p, e)) {
                continue;
            }
            sewn_edges.insert((p, e));
            if piece.copy {
                for half in [false, true] {
                    if half && !meshes[p].is_unfolded() {
                        continue;
                    }
                    for &v in edge(p, half, e) {
                        let (x, y) = (sewing.piece_first[p] + v, sewing.copy_first[p] + v);
                        assert!(
                            has(x, y),
                            "{what}: open centre of {p}: {x} and {y} not sewn"
                        );
                    }
                }
            } else {
                assert!(
                    meshes[p].is_unfolded(),
                    "{what}: an open centre with no other half"
                );
                for (&v, &w) in edge(p, false, e).iter().zip(edge(p, true, e)) {
                    let (x, y) = (sewing.piece_first[p] + v, sewing.piece_first[p] + w);
                    if x == y {
                        shared.insert((p, v));
                    } else {
                        assert!(
                            has(x, y),
                            "{what}: open centre of {p}: {x} and {y} not sewn"
                        );
                    }
                }
            }
        }
    }

    // Every vertex of a sewn edge has its mate; one inside the edge has one only.
    let mut on_seam = vec![false; at as usize];
    for &(p, e) in &sewn_edges {
        for (first, half) in instances(p) {
            let v = edge(p, half, e);
            for (k, &v) in v.iter().enumerate() {
                let g = (first + v) as usize;
                on_seam[g] = true;
                let original = if half {
                    meshes[p].mirror[v as usize]
                } else {
                    v
                };
                let apex = shared.contains(&(p, v)) || shared.contains(&(p, original));
                let inside = k > 0 && k + 1 < edge(p, half, e).len();
                if inside && !apex {
                    assert_eq!(
                        degree[g], 1,
                        "{what}: vertex {g} (piece {p}, edge {e}, {k}) is in {} pairs",
                        degree[g]
                    );
                } else if !apex {
                    assert!(
                        degree[g] >= 1,
                        "{what}: vertex {g} (piece {p}, edge {e}, {k}) has no mate"
                    );
                }
            }
        }
    }
    for (g, &d) in degree.iter().enumerate() {
        assert!(
            d == 0 || on_seam[g],
            "{what}: vertex {g} is sewn and on no seam"
        );
        m.corners += usize::from(d >= 2);
        m.most = m.most.max(d);
    }
    m
}

/// The sewing as bytes, to compare two runs.
pub fn bytes(sewing: &Sewing) -> Vec<u8> {
    let mut out = Vec::new();
    for link in &sewing.links {
        out.extend_from_slice(&link.a.to_le_bytes());
        out.extend_from_slice(&link.b.to_le_bytes());
        out.extend_from_slice(&link.rest0.to_bits().to_le_bytes());
        out.extend_from_slice(&link.rest1.to_bits().to_le_bytes());
    }
    for list in [
        &sewing.source,
        &sewing.piece_first,
        &sewing.copy_first,
        &sewing.unsewn,
    ] {
        for n in list {
            out.extend_from_slice(&n.to_le_bytes());
        }
    }
    for n in [sewing.pairs, sewing.vertices, sewing.unpaired] {
        out.extend_from_slice(&n.to_le_bytes());
    }
    out
}
