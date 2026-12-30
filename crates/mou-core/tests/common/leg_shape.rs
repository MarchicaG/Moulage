//! The shape of the legs of trousers, as numbers: what one sees at a glance and no other check
//! did (M7, "Terzo giro" of `docs/plans/M7-capi-note.md`). Shared by path by
//! `tests/long_garments.rs`, which has the limits, and `examples/make_garments.rs`.
#![allow(clippy::cast_precision_loss)]

use std::collections::HashMap;

use glam::{DVec2, Vec3};
use mou_pattern::outline::PatternPiece;

/// A side or a silhouette is read by chords of this length, mm: shorter ones see the triangles
/// of the body and of the cloth, longer ones no knee.
const CHORD_MM: f32 = 100.0;
/// The leg is read between these heights, mm: from above the hem to the thigh.
const LEG_MM: (f32, f32) = (80.0, 700.0);
/// The hem is left out up to this far above its lowest point, mm: trousers that hold at the waist
/// have it at 90 mm from the ground and more.
const HEM_MM: f32 = 30.0;
/// The heights the silhouette is read at are this far apart, mm (the cloth has a vertex every 15).
const STEP_MM: f32 = 20.0;

/// The largest turn of `at` between two chords that follow each other, degrees, and where:
/// `at(y)` is how far out the leg is at the height `y`.
fn largest_turn(mut low: f32, high: f32, at: impl Fn(f32) -> Option<f32>) -> (f32, f32) {
    let mut worst = (0.0_f32, 0.0);
    low += CHORD_MM;
    while low + CHORD_MM <= high {
        if let (Some(under), Some(here), Some(over)) =
            (at(low - CHORD_MM), at(low), at(low + CHORD_MM))
        {
            let lean = |a: f32, b: f32| ((a - b) / CHORD_MM).atan().to_degrees();
            let turn = (lean(under, here) - lean(here, over)).abs();
            if turn > worst.0 {
                worst = (turn, low);
            }
        }
        low += STEP_MM;
    }
    worst
}

/// The corner in the outside of the left leg of the cloth `pos`, seen from the front: degrees
/// and height, mm.
pub fn silhouette_corner(pos: &[Vec3]) -> (f32, f32) {
    let hem = pos.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    largest_turn(LEG_MM.0.max(hem + HEM_MM), LEG_MM.1, |y| {
        let level = pos.iter().filter(|p| (p.y - y).abs() < 0.6 * STEP_MM);
        level.map(|p| p.x).reduce(f32::max)
    })
}

/// The corner in the two sides of the leg `piece` on the table, whose hem runs along `hem`:
/// degrees and height over the hem, mm. The grain is upright, `y` goes down.
#[allow(clippy::cast_possible_truncation)]
pub fn paper_corner(piece: &PatternPiece, hem: u32, top_mm: f32) -> (f32, f32) {
    let low = (0..piece.edges.len())
        .filter(|&k| piece.edges[k].curve == hem)
        .flat_map(|k| piece.edge_points(k))
        .fold(f64::MAX, |y, p| y.min(p.y));
    // Where the outline crosses the level `up` over the hem, the furthest to a side.
    let side = |up: f32, sign: f64| {
        let y = low - f64::from(up);
        let next = piece.points.iter().cycle().skip(1);
        let across = piece
            .points
            .iter()
            .zip(next)
            .filter(|(a, b): &(&DVec2, &DVec2)| (a.y - y) * (b.y - y) < 0.0)
            .map(|(a, b)| sign * (a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y)));
        across.reduce(f64::max).map(|x| x as f32)
    };
    let [a, b] = [-1.0, 1.0].map(|sign| largest_turn(5.0, top_mm, |up| side(up, sign)));
    if a.0 > b.0 { a } else { b }
}

/// How creased the cloth is in front of the crotch, at the height `crotch`: over the edges
/// inside a piece, their length times the angle between their two triangles, over the area,
/// in radians per metre. A cylinder of radius `r` has `1 / r`: a thigh some 10 to 12.
pub fn creased_at_crotch(pos: &[Vec3], indices: &[u32], crotch: f32) -> f32 {
    let mut first: HashMap<[u32; 2], Vec3> = HashMap::new();
    let (mut turned, mut area) = (0.0, 0.0);
    for t in indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|v| pos[v as usize]);
        let middle = (a + b + c) / 3.0;
        let up = middle.y - crotch;
        if middle.x.abs() > 80.0 || !(-40.0..90.0).contains(&up) || middle.z < 20.0 {
            continue;
        }
        let normal = (b - a).cross(c - a);
        area += 0.5 * normal.length();
        let normal = normal.normalize_or_zero();
        for [u, v] in [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]] {
            if let Some(other) = first.insert([u.min(v), u.max(v)], normal) {
                let angle = other.dot(normal).clamp(-1.0, 1.0).acos();
                turned += pos[u as usize].distance(pos[v as usize]) * angle;
            }
        }
    }
    1000.0 * turned / area
}

/// The height of the fork of the garment itself: the lowest of the cloth on the middle plane, mm.
pub fn fork(pos: &[Vec3]) -> f32 {
    let middle = pos.iter().filter(|p| p.x.abs() < 2.0);
    middle.map(|p| p.y).fold(f32::MAX, f32::min)
}
