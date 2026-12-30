//! Meshes that are mirror images of each other, for pieces whose outlines are (the rings of a
//! flounce, `docs/plans/occhio-note.md`).
//!
//! The solver goes through the triangles in the order of their colours, and squares cut the same
//! way have a direction: two sides of a garment fall alike only if every triangle has one at its
//! mirror image, solved at the same time ([`crate::color`], "Twins"). A piece cut twice or on the
//! fold has that by construction ([`SimMesh::write_mirrored`], [`mesh_piece`]). The rings of a
//! flounce are pieces of their own, all of one shape, and [`mesh_piece`] cuts the squares of all
//! of them the same way: on the hem of the straight skirt a quarter of their triangles had no
//! image, and the waves of the two sides ended up to 94 mm apart.
//!
//! Here instead:
//!
//! - the mesh of the ring that faces another is the image of the other's ([`write_image`]);
//! - the ring that faces itself is meshed by halves, as a piece on the fold, and is a whole piece
//!   again afterwards, with the edges it was asked with ([`mesh_even`]).
//!
//! # Which outlines
//!
//! `A` and `B` face each other ([`faces`]) if `B` is `A` seen in the mirror, `x` to `width − x`:
//! the outline of `A` run backwards is that of `B`, and edge `e` of `A` is edge
//! `(first + n − e) mod n` of `B`, `n` edges in all, `first` being the edge of `B` that edge 0 of
//! `A` is. They have the same corners there within [`EVEN_MM`] and the same segments.
//!
//! No allocation once the buffers have grown; the same input gives the same bytes.

use glam::DVec2;
use mou_pattern::outline::{CentreKind, PatternEdge, PatternPiece};

use crate::mesh::{MeshError, MeshInput, MeshWorkspace, NO_EDGE, SimMesh, mesh_piece, segments};

/// Two corners this near are at each other's image, mm: far under a stitch, far over the rounding
/// of the lengths they come from.
pub const EVEN_MM: f64 = 1e-3;

/// The edge of the image that edge `e` of `n` is.
fn facing(e: usize, first: usize, n: usize) -> usize {
    (first + n - e) % n
}

/// How wide the piece is: the mirror takes `x` to `width − x`.
fn width(piece: &PatternPiece) -> f64 {
    piece.bbox[0].x + piece.bbox[1].x
}

/// Whether the outline `b` is the mirror image of `a`, each with the segments of its edges, edge 0
/// of `a` being edge `first` of `b`. See the [module docs](self).
pub fn faces(a: (&PatternPiece, &[u32]), b: (&PatternPiece, &[u32]), first: usize) -> bool {
    let n = a.0.edges.len();
    if n == 0 || b.0.edges.len() != n || a.1.len() != n || b.1.len() != n || first >= n {
        return false;
    }
    let ends = |piece: &PatternPiece, e: usize| {
        let line = &piece.edges[e].line;
        let last = (line.end as usize).checked_sub(1)?;
        Some([
            *piece.points.get(line.start as usize)?,
            *piece.points.get(last)?,
        ])
    };
    let wide = width(a.0);
    (0..n).all(|e| {
        let to = facing(e, first, n);
        let (Some([from, last]), Some([other, end])) = (ends(a.0, e), ends(b.0, to)) else {
            return false;
        };
        let near = |p: DVec2, q: DVec2| DVec2::new(wide - p.x, p.y).distance(q) <= EVEN_MM;
        a.1[e] == b.1[to]
            && near(from, end)
            && near(last, other)
            && (a.0.edges[e].len_mm - b.0.edges[to].len_mm).abs() <= EVEN_MM
    })
}

/// Writes into `out` the mesh of the piece whose outline is the mirror image of `piece`, meshed as
/// `mesh`, edge 0 of `piece` being its edge `first` ([`faces`]): the same vertices and triangles
/// in the same order. `mesh` is not on the fold.
pub fn write_image(mesh: &SimMesh, piece: &PatternPiece, first: usize, out: &mut SimMesh) {
    mesh.write_mirrored(out);
    let wide = width(piece);
    for p in out.rest.iter_mut().chain(&mut out.fabric) {
        p.x += wide;
    }
    let n = mesh.edges as usize;
    out.edge_at.clear();
    out.edge_vertices.clear();
    out.edge_at.push(0);
    for e in 0..n {
        let of = mesh.edge(facing(e, first, n));
        out.edge_vertices.extend(of.iter().rev());
        out.edge_at.push(small(out.edge_vertices.len()));
    }
    border(out);
}

/// Buffers of [`mesh_even`].
#[derive(Debug, Default)]
pub struct EvenWorkspace {
    half: PatternPiece,
    counts: Vec<u32>,
    centre: Vec<Option<CentreKind>>,
    /// Per edge of the piece, that of the half; [`NO_EDGE`] on the other side.
    of_half: Vec<u32>,
    /// The two tables of the edges while they are written.
    edge_at: Vec<u32>,
    edge_vertices: Vec<u32>,
}

/// [`mesh_piece`] of a piece that is its own mirror image, edge 0 being the image of edge `first`:
/// every triangle has one at its image, [`SimMesh::image_from`] after it. `false`, and nothing
/// written, if the piece is not even or an edge across its middle has an odd number of segments.
///
/// The edges `0..=first` run from the side of the first point to the other, across the middle, and
/// the rest come back, across it once more: the outline of a ring, or of any piece whose outline
/// crosses the middle line twice.
///
/// # Errors
/// As [`mesh_piece`].
pub fn mesh_even(
    input: &MeshInput<'_>,
    first: usize,
    ws: &mut MeshWorkspace,
    even: &mut EvenWorkspace,
    out: &mut SimMesh,
) -> Result<bool, MeshError> {
    let own = (input.piece, input.counts);
    if !input.centre.is_empty() || !faces(own, own, first) || !even.cut(input, first) {
        return Ok(false);
    }
    let half = MeshInput {
        piece: &even.half,
        counts: &even.counts,
        centre: &even.centre,
        ..*input
    };
    mesh_piece(&half, ws, out)?;
    even.whole(input.piece.edges.len(), first, out);
    Ok(true)
}

impl EvenWorkspace {
    /// The half of the piece on the side of its first point, closed along the middle line.
    fn cut(&mut self, input: &MeshInput<'_>, first: usize) -> bool {
        let piece = input.piece;
        let n = piece.edges.len();
        let middle = 0.5 * width(piece);
        let side = (piece.points[0].x - middle).signum();
        // Past the middle by less than the rounding is on it.
        let own = |p: &DVec2| side * (p.x - middle) > EVEN_MM;
        self.half.clear();
        self.counts.clear();
        self.centre.clear();
        self.of_half.clear();
        self.of_half.resize(n, NO_EDGE);
        self.half.points.push(piece.points[0]);
        for e in 0..n {
            let to = facing(e, first, n);
            let there = e <= first;
            let line = &piece.edges[e].line;
            let line = &piece.points[line.start as usize..line.end as usize];
            // The one of the two edges on this side, and the part on this side of one across.
            if to == e {
                if !input.counts[e].is_multiple_of(2) {
                    return false;
                }
                let Some(at) = crossing(line, middle, own) else {
                    return false;
                };
                if there {
                    self.half
                        .points
                        .extend(line[1..].iter().take_while(|p| own(p)));
                    self.half.points.push(at);
                    self.edge(piece, e, input.counts[e] / 2);
                } else {
                    self.fold(at, input.step_mm);
                    self.half.points.extend(line.iter().skip_while(|p| !own(p)));
                    self.edge(piece, e, input.counts[e] / 2);
                }
            } else if there == (e < to) {
                // Back from the other side without an edge across: the corner is on the middle.
                if !there && self.centre.iter().all(Option::is_none) {
                    self.fold(DVec2::new(middle, line[0].y), input.step_mm);
                }
                self.half.points.extend(&line[1..]);
                if there && e + 1 == to {
                    self.half.points.last_mut().expect("just written").x = middle;
                }
                self.edge(piece, e, input.counts[e]);
            }
        }
        // It ends where it started, to the bit, as the outline does.
        self.half.rim_at.extend(0..small(self.half.points.len()));
        let (mut min, mut max) = (DVec2::MAX, DVec2::MIN);
        for p in &self.half.points {
            (min, max) = (min.min(*p), max.max(*p));
        }
        self.half.bbox = [min, max];
        true
    }

    /// The edge from the last one to the last point is edge `e` of the piece, or its own half.
    fn edge(&mut self, piece: &PatternPiece, e: usize, count: u32) {
        self.of_half[e] = small(self.half.edges.len());
        self.close(&piece.edges[e], count, None);
    }

    /// The middle line, from the last point to `to`.
    fn fold(&mut self, to: DVec2, step_mm: f64) {
        let from = self.half.points.last().copied().unwrap_or(to);
        self.half.points.push(to);
        let like = self.half.edges.last().cloned();
        if let Some(like) = like {
            let count = segments(from.distance(to), step_mm);
            self.close(&like, count, Some(CentreKind::Fold));
        }
    }

    fn close(&mut self, like: &PatternEdge, count: u32, centre: Option<CentreKind>) {
        let from = self.half.edges.last().map_or(0, |e| e.line.end - 1);
        let range = from..small(self.half.points.len());
        let points = &self.half.points[from as usize..];
        let len_mm = points.windows(2).map(|w| w[0].distance(w[1])).sum();
        self.half.edges.push(PatternEdge {
            line: range,
            len_mm,
            ..like.clone()
        });
        self.counts.push(count);
        self.centre.push(centre);
    }

    /// The two halves of `mesh` are one piece of `n` edges again.
    fn whole(&mut self, n: usize, first: usize, mesh: &mut SimMesh) {
        self.edge_at.clear();
        self.edge_vertices.clear();
        self.edge_at.push(0);
        for e in 0..n {
            let to = facing(e, first, n);
            let own = |e: usize| {
                let half = self.of_half[e];
                (half != NO_EDGE).then_some(half as usize)
            };
            let here = own(e).map_or(&[][..], |half| mesh.edge(half));
            let there = own(to).map_or(&[][..], |half| mesh.mirrored_edge(half));
            let vertices = &mut self.edge_vertices;
            if to != e {
                // One of the two is empty.
                vertices.extend(here);
                vertices.extend(there.iter().rev());
            } else if e <= first {
                vertices.extend(here);
                vertices.extend(there.iter().rev().skip(1));
            } else {
                vertices.extend(there.iter().rev());
                vertices.extend(here.iter().skip(1));
            }
            self.edge_at.push(small(self.edge_vertices.len()));
        }
        std::mem::swap(&mut mesh.edge_at, &mut self.edge_at);
        std::mem::swap(&mut mesh.edge_vertices, &mut self.edge_vertices);
        mesh.edges = small(n);
        mesh.mirror.clear();
        mesh.mirrored_from = small(mesh.rest.len());
        mesh.first_half = small(mesh.triangles.len());
        border(mesh);
    }
}

/// Where `line` crosses the middle, `own` being the points on one side of it.
fn crossing(line: &[DVec2], middle: f64, own: impl Fn(&DVec2) -> bool) -> Option<DVec2> {
    let at = line.windows(2).find(|w| own(&w[0]) != own(&w[1]))?;
    let share = (middle - at[0].x) / (at[1].x - at[0].x);
    let y = at[0].y + share.clamp(0.0, 1.0) * (at[1].y - at[0].y);
    Some(DVec2::new(middle, y))
}

/// The stretch and the place of every vertex of the border, from the vertices of the stretches.
fn border(mesh: &mut SimMesh) {
    mesh.vertex_edge.fill(NO_EDGE);
    mesh.vertex_frac.fill(0.0);
    for e in 0..mesh.edges {
        let (from, to) = (mesh.edge_at[e as usize], mesh.edge_at[e as usize + 1]);
        // The last is the first of the next stretch.
        for k in from..to.saturating_sub(1) {
            let v = mesh.edge_vertices[k as usize] as usize;
            mesh.vertex_edge[v] = e;
            mesh.vertex_frac[v] = f64::from(k - from) / f64::from(to - 1 - from);
        }
    }
}

fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
