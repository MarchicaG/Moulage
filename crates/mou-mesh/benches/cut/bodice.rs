//! Bodice lines on the real body, shared by the benchmark of the overlay
//! (`benches/cut/overlay.rs`) and its test (`tests/cut_overlay.rs`).
//!
//! They stand in for the reference garments of M2-T09 until those exist: the
//! lines of a princess bodice with waist darts and a back yoke, about as
//! many points and crossings as a traced one. `mou-mesh` has no geodesics, so
//! the lines are of two kinds:
//!
//! - reference lines of the asset (waist, neck, armholes, shoulders, sides,
//!   centre front and back, bust): fixed on the topology, the same at every
//!   size; the centre lines run along mesh edges and through vertices;
//! - plane sections of the body *at the size given* (princess lines, darts,
//!   hem, yoke): they change with the size, cross the others inside faces
//!   and end in the open like lines drawn a little too far.
//!
//! Both princess line and dart pass through the bust point, which is also a
//! point of the bust line: three curves within a rounding of one place.

use glam::{DVec3, Vec3A};
use mou_mesh::body::recipes::section_loops;
use mou_mesh::body::{BodyAsset, LandmarkKey, RefLineKey};
use mou_mesh::{PathPoint, SurfacePath, Topology};

/// A line of the bodice.
pub struct Line {
    pub name: &'static str,
    pub path: SurfacePath,
}

/// The reference lines a bodice is made of.
const REFERENCE: [(&str, RefLineKey); 11] = [
    ("waist", RefLineKey::Waist),
    ("bust", RefLineKey::Bust),
    ("neck", RefLineKey::NeckBase),
    ("armhole left", RefLineKey::ArmholeL),
    ("armhole right", RefLineKey::ArmholeR),
    ("shoulder left", RefLineKey::ShoulderLineL),
    ("shoulder right", RefLineKey::ShoulderLineR),
    ("side left", RefLineKey::SideL),
    ("side right", RefLineKey::SideR),
    ("centre front", RefLineKey::CenterFront),
    ("centre back", RefLineKey::CenterBack),
];

/// How far, mm, the computed lines run past the lines they end on.
const OVERSHOOT_MM: f64 = 8.0;

/// Angle between the plane of a dart and the one of the princess line,
/// around the vertical through the bust point.
const DART_ANGLE: f64 = 0.45;

/// The loops where the plane through `through` with normal `normal` cuts
/// the body.
fn plane_loops(topo: &Topology, pos: &[Vec3A], normal: DVec3, through: DVec3) -> Vec<SurfacePath> {
    let field: Vec<f64> = pos
        .iter()
        .map(|p| (p.as_dvec3() - through).dot(normal))
        .collect();
    section_loops(topo, &field).expect("the body is closed")
}

/// Of `loops`, the one that passes closest to `target`.
fn nearest(topo: &Topology, pos: &[Vec3A], loops: Vec<SurfacePath>, target: DVec3) -> SurfacePath {
    let distance = |path: &SurfacePath| {
        path.points
            .iter()
            .map(|p| p.position_f64(topo, pos).distance_squared(target))
            .fold(f64::INFINITY, f64::min)
    };
    loops
        .into_iter()
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        .expect("the plane cuts the body")
}

/// The longest run of consecutive points of the closed `path` that `keep`
/// accepts, as an open path.
fn clip(
    topo: &Topology,
    pos: &[Vec3A],
    path: &SurfacePath,
    keep: impl Fn(DVec3) -> bool,
) -> SurfacePath {
    let kept: Vec<bool> = path
        .points
        .iter()
        .map(|p| keep(p.position_f64(topo, pos)))
        .collect();
    let n = kept.len();
    // Start from a point that is left out, so that no run wraps around.
    let start = kept
        .iter()
        .position(|&k| !k)
        .expect("the clip leaves something out");
    let mut best: &[PathPoint] = &[];
    let rotated: Vec<PathPoint> = (0..n).map(|i| path.points[(start + i) % n]).collect();
    let flags: Vec<bool> = (0..n).map(|i| kept[(start + i) % n]).collect();
    let mut from = 0;
    while from < n {
        if !flags[from] {
            from += 1;
            continue;
        }
        let to = from + flags[from..].iter().take_while(|&&k| k).count();
        if to - from > best.len() {
            best = &rotated[from..to];
        }
        from = to;
    }
    SurfacePath {
        points: best.to_vec(),
        closed: false,
    }
}

/// The lines of a princess bodice on the body with vertex positions `pos`.
///
/// # Panics
/// If the asset has no references (it is not the female body).
pub fn bodice_lines(asset: &BodyAsset, pos: &[Vec3A]) -> Vec<Line> {
    let topo = &asset.topology;
    let at = |key: LandmarkKey| {
        asset
            .refs
            .landmark_position(key, topo, pos)
            .expect("the body has every landmark")
    };
    let mut lines: Vec<Line> = REFERENCE
        .iter()
        .map(|&(name, key)| Line {
            name,
            path: asset
                .refs
                .line(key)
                .expect("the body has every line")
                .clone(),
        })
        .collect();

    let waist = at(LandmarkKey::WaistFront).y;
    let shoulder = at(LandmarkKey::ShoulderL)
        .y
        .max(at(LandmarkKey::NeckSideL).y);
    let side = at(LandmarkKey::WaistSideL).z;
    for (apex, sign, names) in [
        (
            at(LandmarkKey::BustApexL),
            1.0,
            ["princess front left", "princess back left", "dart left"],
        ),
        (
            at(LandmarkKey::BustApexR),
            -1.0,
            ["princess front right", "princess back right", "dart right"],
        ),
    ] {
        // Princess lines: the vertical plane through the bust point, from
        // below the waist to above the shoulder, front and back.
        let plane = nearest(topo, pos, plane_loops(topo, pos, DVec3::X, apex), apex);
        let tall = |p: DVec3| p.y > waist - OVERSHOOT_MM && p.y < shoulder + OVERSHOOT_MM;
        lines.push(Line {
            name: names[0],
            path: clip(topo, pos, &plane, |p| tall(p) && p.z > side),
        });
        lines.push(Line {
            name: names[1],
            path: clip(topo, pos, &plane, |p| tall(p) && p.z < side),
        });
        // Waist dart: a plane turned about the vertical through the bust
        // point, from just below the waist to just past the bust point.
        let normal = DVec3::new(DART_ANGLE.cos(), 0.0, sign * DART_ANGLE.sin());
        let plane = nearest(topo, pos, plane_loops(topo, pos, normal, apex), apex);
        lines.push(Line {
            name: names[2],
            path: clip(topo, pos, &plane, |p| {
                p.z > side && p.y > waist - OVERSHOOT_MM && p.y < apex.y + OVERSHOOT_MM
            }),
        });
    }

    // Hem: a level line between waist and crotch, all around.
    let hem = DVec3::new(0.0, waist - 0.45 * (waist - at(LandmarkKey::Crotch).y), 0.0);
    let loops = plane_loops(topo, pos, DVec3::Y, hem);
    let longest = loops
        .into_iter()
        .max_by_key(|path| path.points.len())
        .expect("the plane cuts the body");
    lines.push(Line {
        name: "hem",
        path: longest,
    });

    // Back yoke: a level line between nape and underarm, across the back
    // from one arm to the other.
    let nape = at(LandmarkKey::NeckBack);
    let level = DVec3::new(
        0.0,
        f64::midpoint(nape.y, at(LandmarkKey::UnderarmL).y),
        nape.z,
    );
    let reach = at(LandmarkKey::ShoulderL).x.abs() + OVERSHOOT_MM;
    let plane = nearest(topo, pos, plane_loops(topo, pos, DVec3::Y, level), level);
    lines.push(Line {
        name: "yoke",
        path: clip(topo, pos, &plane, |p| p.z < side && p.x.abs() < reach),
    });
    lines
}
