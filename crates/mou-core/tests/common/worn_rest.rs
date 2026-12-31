//! What the tests read of a garment at rest on the GPU: the hem as a ring and what it closes
//! seen from above, the triangles that cross, the widest seam and the cloth that is crushed.

use std::collections::HashSet;
use std::fmt::Write as _;

use glam::{DVec2, Vec3};
use mou_core::App;
use mou_core::scene::trim::{HEM, REACH_MM};
use mou_sim::cross::{CrossWork, crossings, weld_classes};

/// A crest of the hem stands this far out of the troughs on both its sides, mm.
const WAVE_MM: f32 = 12.0;

/// The hem as a ring: the vertices of the hem in the order they have around the body at
/// the pose, the place of each as a share of the ring, in hundredths.
pub struct Ring {
    pub order: Vec<u32>,
    /// The axis the garment hangs round: `x`, `z`.
    axis: [f32; 2],
}

impl Ring {
    pub fn of(app: &App) -> Self {
        let drape = &app.engine().scene().drape;
        let garment = drape.garment().expect("the garment worn");
        let at = |v: usize| Vec3::from_slice(&garment.positions[v][..3]);
        let hem: Vec<u32> = drape
            .trim()
            .iter()
            .enumerate()
            .filter(|(_, t)| t[0][HEM] > REACH_MM - 0.5 && t[1][HEM] >= 0.0)
            .map(|(v, _)| v as u32)
            .collect();
        let n = hem.len() as f32;
        let axis = hem.iter().fold([0.0, 0.0], |a, &v| {
            [a[0] + at(v as usize).x / n, a[1] + at(v as usize).z / n]
        });
        // From the front (+z) round by the side of +x.
        let angle = |v: u32| {
            let p = at(v as usize);
            (p.x - axis[0])
                .atan2(p.z - axis[1])
                .rem_euclid(std::f32::consts::TAU)
        };
        let mut order = hem;
        order.sort_by(|&a, &b| angle(a).total_cmp(&angle(b)));
        Self { order, axis }
    }

    pub fn radius(&self, pos: &[Vec3], k: usize) -> f32 {
        let p = pos[self.order[k % self.order.len()] as usize];
        (p.x - self.axis[0]).hypot(p.z - self.axis[1])
    }

    /// The shares of the ring where `is` holds, runs of neighbours as one.
    pub fn shares(&self, is: impl Fn(u32) -> bool) -> Vec<u32> {
        let n = self.order.len();
        let mut out = Vec::new();
        let mut last = None;
        for (k, &v) in self.order.iter().enumerate() {
            if is(v) {
                if last.is_none_or(|l| k - l > 3) {
                    out.push((100 * k / n) as u32);
                }
                last = Some(k);
            }
        }
        out
    }

    /// How long the ring is, mm.
    pub fn length(&self, pos: &[Vec3]) -> f32 {
        let n = self.order.len();
        (0..n)
            .map(|k| pos[self.order[k] as usize].distance(pos[self.order[(k + 1) % n] as usize]))
            .sum()
    }

    /// The area the ring closes as seen from above, mm²: the shoelace formula, so a loop of a
    /// ring that crosses itself counts as many times as the ring goes round it, with its sign.
    pub fn area(&self, pos: &[Vec3]) -> f64 {
        let n = self.order.len();
        let flat = |k: usize| {
            let p = pos[self.order[k % n] as usize];
            DVec2::new(f64::from(p.x - self.axis[0]), f64::from(p.z - self.axis[1]))
        };
        let twice: f64 = (0..n).map(|k| flat(k).perp_dot(flat(k + 1))).sum();
        0.5 * twice.abs()
    }

    /// Neighbours of the ring that are neither the two ends of a side of a triangle nor sewn
    /// to each other: 0 when the order around the body at the pose is that of the hem.
    pub fn breaks(&self, app: &App) -> usize {
        let garment = app.engine().scene().drape.garment().expect("worn");
        let mut weld = Vec::new();
        weld_classes(garment.vertex_count(), &garment.links, &mut weld);
        let class = |v: u32| weld[v as usize];
        let sides: HashSet<[u32; 2]> = garment
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|t| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]])
            .flat_map(|[a, b]| [[class(a), class(b)], [class(b), class(a)]])
            .collect();
        let n = self.order.len();
        (0..n)
            .map(|k| [class(self.order[k]), class(self.order[(k + 1) % n])])
            .filter(|side| side[0] != side[1] && !sides.contains(side))
            .count()
    }

    /// The crests, in order from the lowest trough: the place of each in hundredths of the
    /// ring, how far from the axis it is and how far the trough after it, mm.
    pub fn crests(&self, pos: &[Vec3]) -> Vec<(usize, f32, f32)> {
        let n = self.order.len();
        let radii: Vec<f32> = (0..n)
            .map(|k| {
                (self.radius(pos, k + n - 1) + self.radius(pos, k) + self.radius(pos, k + 1)) / 3.0
            })
            .collect();
        // From the lowest point, so that no wave is cut by the start.
        let start = (0..n)
            .min_by(|&one, &other| radii[one].total_cmp(&radii[other]))
            .expect("a ring");
        let (mut low, mut high, mut high_at, mut rising) =
            (radii[start], radii[start], start, true);
        let mut crests = Vec::new();
        for step in 1..=n {
            let at = (start + step) % n;
            let here = radii[at];
            if rising {
                if here > high {
                    (high, high_at) = (here, at);
                }
                if here < high - WAVE_MM && high > low + WAVE_MM {
                    rising = false;
                    low = here;
                }
            } else {
                low = low.min(here);
                if here > low + WAVE_MM || step == n {
                    crests.push((100 * high_at / n, high, low));
                    rising = true;
                    (high, high_at) = (here, at);
                }
            }
        }
        crests
    }

    /// One line: the length of the ring, and its crests as `share:crest/trough`.
    pub fn waves(&self, pos: &[Vec3]) -> String {
        let crests = self.crests(pos);
        let mut said = format!(
            "{:2} crests, {} crossings from above, ring {:5.0} mm;",
            crests.len(),
            self.crossings(pos),
            self.length(pos)
        );
        for (at, high, low) in crests {
            let _ = write!(said, " {at}:{high:.0}/{low:.0}");
        }
        said
    }

    /// How many times the ring crosses itself as seen from above: a wave folded over. A
    /// count to read, not a predicate that anything is decided by: two sides count when
    /// each has the ends of the other strictly on its two sides, in floats.
    pub fn crossings(&self, pos: &[Vec3]) -> usize {
        let n = self.order.len();
        let flat = |k: usize| {
            let point = pos[self.order[k % n] as usize];
            DVec2::new(f64::from(point.x), f64::from(point.z))
        };
        let apart = |from: DVec2, to: DVec2, one: DVec2, other: DVec2| {
            (to - from).perp_dot(one - from) * (to - from).perp_dot(other - from) < 0.0
        };
        let mut loops = 0;
        for first in 0..n {
            for second in first + 2..n {
                if first == 0 && second == n - 1 {
                    continue;
                }
                let (from, to) = (flat(first), flat(first + 1));
                let (one, other) = (flat(second), flat(second + 1));
                if apart(from, to, one, other) && apart(one, other, from, to) {
                    loops += 1;
                }
            }
        }
        loops
    }
}

/// The pairs of triangles of the garment worn that cross, the seams aside.
pub fn crossed(app: &App, pos: &[Vec3]) -> u32 {
    let garment = app.engine().scene().drape.garment().expect("worn");
    let at: Vec<[f32; 4]> = pos.iter().map(|p| [p.x, p.y, p.z, 0.0]).collect();
    let mut weld = Vec::new();
    weld_classes(garment.vertex_count(), &garment.links, &mut weld);
    crossings(&at, &garment.indices, &weld, &mut CrossWork::new()).pairs
}

/// The seam pair that is furthest apart, mm, and where it is.
pub fn widest_seam(app: &App, pos: &[Vec3]) -> (f32, Vec3) {
    let scene = &app.engine().scene().drape;
    let garment = scene.garment().expect("worn");
    let pairs = scene.sewing().pairs;
    let (gap, a) = garment
        .links
        .iter()
        .zip(&garment.link_source)
        .filter(|(_, source)| **source < pairs)
        .map(|(l, _)| (pos[l.a as usize].distance(pos[l.b as usize]), l.a))
        .fold(
            (0.0, 0),
            |worst, seam| if seam.0 > worst.0 { seam } else { worst },
        );
    (gap, pos[a as usize])
}

/// Narrower than this of its width on the paper a triangle counts as crushed.
pub const CRUSHED: f32 = 0.9;

/// The cloth that is narrower than on the paper ([`crushed_cloth`]).
pub struct Crush {
    /// The paper of the triangles narrower than [`CRUSHED`], and of all, cm².
    pub cm2: f32,
    pub of_cm2: f32,
    /// Of their width on the paper, what those triangles keep: the mean by area and the least.
    pub kept: f32,
    pub least: f32,
    /// The heights they are between, mm.
    pub low: f32,
    pub high: f32,
}

/// How much of the cloth is narrower than on the paper, and by how much: threads pushed
/// together in the plane of the cloth instead of folding out of it. Per triangle the smaller
/// principal stretch of the map from the paper to the garment worn (the square root of the
/// smaller eigenvalue of `FᵀF`, `F` the 3×2 gradient of that map); 1 is the width on the paper.
pub fn crushed_cloth(app: &App, pos: &[Vec3]) -> Crush {
    let garment = app.engine().scene().drape.garment().expect("worn");
    let (mut all, mut area, mut kept, mut least) = (0.0_f32, 0.0_f32, 0.0_f32, 1.0_f32);
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for corners in garment.indices.as_chunks::<3>().0 {
        let at = corners.map(|v| pos[v as usize]);
        let paper = corners.map(|v| glam::Vec2::from(garment.rest[v as usize].uv));
        let (u1, u2) = (paper[1] - paper[0], paper[2] - paper[0]);
        let det = u1.perp_dot(u2);
        if det.abs() < 1e-6 {
            continue;
        }
        let (e1, e2) = (at[1] - at[0], at[2] - at[0]);
        // The columns of F: where the two axes of the paper go.
        let weft = (e1 * u2.y - e2 * u1.y) / det;
        let warp = (e2 * u1.x - e1 * u2.x) / det;
        // FᵀF = [[ww, wv], [wv, vv]]: its smaller eigenvalue is the mean of the diagonal less
        // the root of the discriminant.
        let (ww, wv, vv) = (weft.dot(weft), weft.dot(warp), warp.dot(warp));
        let smaller = f32::midpoint(ww, vv) - (0.25 * (ww - vv) * (ww - vv) + wv * wv).sqrt();
        let narrow = smaller.max(0.0).sqrt();
        let sheet = 0.5 * det.abs();
        all += sheet;
        if narrow < CRUSHED {
            area += sheet;
            kept += sheet * narrow;
            least = least.min(narrow);
            let height = (at[0].y + at[1].y + at[2].y) / 3.0;
            (low, high) = (low.min(height), high.max(height));
        }
    }
    Crush {
        cm2: area / 100.0,
        of_cm2: all / 100.0,
        kept: if area > 0.0 { kept / area } else { 1.0 },
        least,
        low,
        high,
    }
}
