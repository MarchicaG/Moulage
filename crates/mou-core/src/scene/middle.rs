//! Where the middle of the body is on the pieces of a garment drawn without the mirror, for the
//! print.
//!
//! With the mirror on, the middle line cuts the pieces and their edges on it say so
//! (`scene::pattern`, M3-T18). With it off no edge is a centre: half a garment has a plain edge
//! there, and a piece drawn across the middle has nothing. The two facts are read here on the
//! outline of the piece on the body, which [`MirrorScene::path_side`] tells left from right:
//!
//! - an edge that **runs along** the middle, all its points within [`MIDDLE_MM`] of it;
//! - a place where the outline **crosses** it, from one half to the other. Not on a dart, whose
//!   legs may run down the middle: it closes there.
//!
//! Nothing of it is asked while the pattern is edited: it is found when the PDF is written, or a
//! size of a nested one is kept.

use glam::{DVec2, Vec3A};
use mou_io::pdf::{CentreMark, CentreOn};
use mou_mesh::Topology;
use mou_mesh::body::Side;
use mou_pattern::outline::PatternPiece;
use mou_pattern::piece::{PieceMesh, RimKind};
use mou_pattern::sheet::CentreSide;

use super::mirror::MirrorScene;

/// A point of the outline this near to the middle is on it, mm.
const MIDDLE_MM: f32 = 1.0;
/// An edge along the middle shorter than this is only where the outline crosses it, mm.
const ALONG_MIN_MM: f32 = 20.0;

/// The marks of piece `piece` of the print, whose outline as it is printed is `outline`, on the
/// body with the vertices `body`.
pub(super) fn marks_of(
    piece: u32,
    (mesh, outline): (&PieceMesh, &PatternPiece),
    mirror: &MirrorScene,
    (topo, body): (&Topology, &[Vec3A]),
    out: &mut Vec<CentreMark>,
) {
    let count = mesh.rim.len();
    if count < 3 || outline.edges.len() != mesh.rim_arcs.len() {
        return;
    }
    let rim: Vec<(Vec3A, Option<Side>)> = (mesh.rim.iter())
        .map(|&v| {
            let point = &mesh.points[v as usize];
            let at = point.position(topo, body);
            let near = at.x.abs() <= MIDDLE_MM;
            (at, mirror.path_side(topo, point).filter(|_| !near))
        })
        .collect();
    let at = |k: usize| rim[k % count].0;
    let long = |from: usize, to: usize| (from..to).map(|k| at(k).distance(at(k + 1))).sum::<f32>();
    let side = |p: Vec3A| {
        let near = |i: usize| {
            let line = mirror.path_points(i, topo, body);
            line.map(|q| q.distance_squared(p))
                .fold(f32::INFINITY, f32::min)
        };
        if near(0) <= near(1) {
            CentreSide::Front
        } else {
            CentreSide::Back
        }
    };
    for (edge, arc) in (0..).zip(&mesh.rim_arcs) {
        let (from, to) = (arc.rim.start as usize, arc.rim.end as usize);
        let on = (from..=to).all(|k| rim[k % count].1.is_none());
        if arc.kind != RimKind::Dart && on && long(from, to) >= ALONG_MIN_MM {
            out.push(CentreMark {
                piece,
                side: side(at(usize::midpoint(from, to))),
                on: CentreOn::Edge(edge),
            });
        }
    }
    // Round the outline once, from a point off the middle.
    let Some(first) = rim.iter().position(|(_, side)| side.is_some()) else {
        return;
    };
    let mut last = first;
    for k in first + 1..=first + count {
        let (before, now) = (rim[last % count].1, rim[k % count].1);
        if now.is_none() {
            continue;
        }
        if before != now && long(last + 1, k - 1) < ALONG_MIN_MM {
            // Between two points off it, or at the middle one of those on it.
            let (vertex, part) = if k == last + 1 {
                let (a, b) = (at(last).x, at(k).x);
                (last, a / (a - b))
            } else {
                (usize::midpoint(last + 1, k - 1), 0.0)
            };
            let found = place(mesh, outline, vertex % count, part, long);
            out.extend(found.map(|(at_piece, along)| CentreMark {
                piece,
                side: side(at(vertex).lerp(at(vertex + 1), part)),
                on: CentreOn::Point {
                    at: at_piece,
                    along,
                },
            }));
        }
        last = k;
    }
}

/// The point of `outline` that is `part` of the way from rim vertex `vertex` to the next, and the
/// unit direction of the outline there; `None` on a dart. `long`: between two rim vertices, on the
/// body.
fn place(
    mesh: &PieceMesh,
    outline: &PatternPiece,
    vertex: usize,
    part: f32,
    long: impl Fn(usize, usize) -> f32,
) -> Option<(DVec2, DVec2)> {
    let holds = |r: &std::ops::Range<u32>| (r.start as usize..r.end as usize).contains(&vertex);
    let edge = mesh.rim_arcs.iter().position(|a| holds(&a.rim))?;
    if mesh.rim_arcs[edge].kind == RimKind::Dart {
        return None;
    }
    let line = &outline.edges[edge].line;
    let line = line.start as usize..line.end as usize;
    let rims = outline.rim_at.get(line.clone())?;
    let q = (rims.windows(2)).position(|w| (w[0] as usize..w[1] as usize).contains(&vertex))?;
    let (from, to) = (rims[q] as usize, rims[q + 1] as usize);
    let before = long(from, vertex) + part * long(vertex, vertex + 1);
    let part = f64::from(before / long(from, to).max(f32::MIN_POSITIVE));
    let points = outline.points.get(line)?;
    let (a, b) = (*points.get(q)?, *points.get(q + 1)?);
    let along = (b - a).try_normalize()?;
    Some((a.lerp(b, part.clamp(0.0, 1.0)), along))
}
