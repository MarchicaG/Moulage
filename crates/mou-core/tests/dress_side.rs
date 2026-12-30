//! M4-T20b: a probe of the side of the skirt of `abito` at 42, ease 5 mm, form on (the
//! dark slit of `out/prove/M4-b/schermate/fermo-abito.png`). Prints what it finds: the seams
//! and loops of the garment, the sections of the skirt at the side, the first step at which
//! the front and the back of the skirt pass through each other and how many triangles do at
//! rest (`docs/plans/M4-note.md`, "Da T20b"), and how many of the two halves of the back do
//! along the centre back ("Da T20c"). The crossings are counted in `f32`, not with
//! exact predicates: a diagnosis, not a check.
//!
//! ```text
//! cargo test -p mou-core --release --features gpu --test dress_side -- --ignored --nocapture
//! ```
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    // A probe: the names of geometry, read once.
    clippy::many_single_char_names,
    clippy::chunks_exact_to_as_chunks,
    clippy::nonminimal_bool,
    clippy::manual_midpoint,
    clippy::float_cmp
)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;

use std::collections::{BTreeMap, BTreeSet};

use drape_app::{Clock, app_sized, gpu_or_skip, positions};
use glam::Vec3;
use mou_core::{Command, Edit};
use mou_render::PhysicalSize;
use mou_sim::cpu::BAND_JUMP;

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

fn mesh_of(base: &[u32], v: u32) -> usize {
    base.partition_point(|&b| b <= v) - 1
}

#[test]
#[ignore = "a probe: prints what it finds"]
fn the_side_of_the_dress() {
    for size in [42, 44] {
        probe(size);
    }
}

fn probe(size: u32) {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let mut app = app_sized(gpu, ABITO, PhysicalSize::new(128, 128), size);
    app.set_drape_speed(4.0);
    let engine = app.engine_mut();
    engine.submit(Command::Edit {
        edit: Edit::SetForm { amount: 1.0 },
        gesture: None,
    });
    engine.submit(Command::Edit {
        edit: Edit::SetEase { mm: 5.0 },
        gesture: None,
    });
    engine.settle();
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    let (_, frames) = clock.until_still(&mut app);
    let pos = positions(&app);
    let scene = &app.engine().scene().drape;
    let garment = scene.garment().expect("worn");
    let sewing = scene.sewing();
    let loops = scene.loops();
    println!(
        "abito {size}: still after {frames} frames, {} vertices, {} pairs, unsewn seams {:?}, \
         unpaired edges {}, open chains {}, open edges {}",
        pos.len(),
        sewing.pairs,
        sewing.unsewn,
        sewing.unpaired,
        loops.open_chains,
        loops.open_edges
    );
    let base = &garment.vertex_base;
    for m in 0..base.len() - 1 {
        let (lo, hi) = (base[m] as usize, base[m + 1] as usize);
        let (mut min, mut max) = (Vec3::MAX, Vec3::MIN);
        for p in &pos[lo..hi] {
            min = min.min(*p);
            max = max.max(*p);
        }
        println!("  mesh {m}: vertices {lo}..{hi}, from {min:.0} to {max:.0}");
    }
    for k in 0..loops.class.len() {
        let ring = loops.ring(k);
        let (mut min, mut max) = (Vec3::MAX, Vec3::MIN);
        for &v in ring {
            let p = pos[(v & !BAND_JUMP) as usize];
            min = min.min(p);
            max = max.max(p);
        }
        println!(
            "  loop {k}: {:?}, cosine {:.2}, {} vertices, {} seams, from {min:.0} to {max:.0}",
            loops.class[k],
            loops.cosine[k],
            ring.len(),
            loops.jumps(k)
        );
    }
    // Boundary edges of the meshes, and which are sewn.
    let mut edges: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for t in garment.indices.chunks_exact(3) {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let mut paired = vec![false; pos.len()];
    for link in &sewing.links[..sewing.pairs as usize] {
        paired[link.a as usize] = true;
        paired[link.b as usize] = true;
    }
    let mut on_loop = vec![false; pos.len()];
    for &v in &loops.vertices {
        on_loop[(v & !BAND_JUMP) as usize] = true;
    }
    let boundary: Vec<(u32, u32)> = edges
        .iter()
        .filter(|(_, n)| **n == 1)
        .map(|(e, _)| *e)
        .collect();
    let free_not_loop: Vec<&(u32, u32)> = boundary
        .iter()
        .filter(|(a, b)| {
            !(paired[*a as usize] && paired[*b as usize])
                && !(on_loop[*a as usize] && on_loop[*b as usize])
        })
        .collect();
    println!(
        "  boundary edges {}, of which neither sewn at both ends nor on a loop: {}",
        boundary.len(),
        free_not_loop.len()
    );
    for (a, b) in free_not_loop.iter().take(40) {
        println!(
            "    {a}-{b} (mesh {}) {:.1} {:.1}",
            mesh_of(base, *a),
            pos[*a as usize],
            pos[*b as usize]
        );
    }
    // The pairs: how open, at the side of the skirt (below the waist, the widest |x|).
    let mut worst = (0.0_f32, 0_usize);
    for (i, link) in sewing.links[..sewing.pairs as usize].iter().enumerate() {
        let gap = pos[link.a as usize].distance(pos[link.b as usize]);
        if gap > worst.0 {
            worst = (gap, i);
        }
    }
    let l = sewing.links[worst.1];
    println!(
        "  widest pair {:.3} mm, {}-{} at {:.1}",
        worst.0, l.a, l.b, pos[l.a as usize]
    );
    sections(&pos, &garment.indices, base);
    for y in [800.0_f32, 640.0, 520.0] {
        for m in [3, 4] {
            for (c, chain) in section(&pos, &garment.indices, base, m, y)
                .iter()
                .enumerate()
            {
                let pts: Vec<String> = chain
                    .iter()
                    .filter(|p| p.x > 140.0)
                    .map(|p| format!("({:.0},{:.0})", p.x, p.z))
                    .collect();
                println!("  y {y} mesh {m} chain {c} x>140 (x,z): {}", pts.join(" "));
            }
        }
    }
    // Cross-sections of the skirt: per height, per mesh, the outermost |x| reached and where.
    for y in [900.0_f32, 800.0, 700.0, 650.0, 600.0, 550.0] {
        let mut by_mesh: BTreeMap<usize, Vec<Vec3>> = BTreeMap::new();
        for t in garment.indices.chunks_exact(3) {
            let p = [0, 1, 2].map(|k| pos[t[k] as usize]);
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                let (a, b) = (p[i], p[j]);
                if (a.y - y) * (b.y - y) < 0.0 {
                    let s = (y - a.y) / (b.y - a.y);
                    by_mesh
                        .entry(mesh_of(base, t[0]))
                        .or_default()
                        .push(a + (b - a) * s);
                }
            }
        }
        let said: Vec<String> = by_mesh
            .iter()
            .map(|(m, pts)| {
                let out = pts
                    .iter()
                    .copied()
                    .max_by(|a, b| a.x.total_cmp(&b.x))
                    .expect("a point");
                let z = pts.iter().map(|p| p.z).fold(f32::MIN, f32::max);
                format!("m{m} x≤{:.1} at z {:.1} (z≤{z:.0})", out.x, out.z)
            })
            .collect();
        println!("  y {y}: {}", said.join(", "));
    }
}

/// The section of mesh `m` by the plane at height `y`, as chains of points in order.
fn section(pos: &[Vec3], indices: &[u32], base: &[u32], m: usize, y: f32) -> Vec<Vec<Vec3>> {
    type Key = (u32, u32);
    let mut next: BTreeMap<Key, Vec<Key>> = BTreeMap::new();
    let mut at: BTreeMap<Key, Vec3> = BTreeMap::new();
    for t in indices.chunks_exact(3) {
        if mesh_of(base, t[0]) != m {
            continue;
        }
        let mut cut = Vec::new();
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            let (a, b) = (pos[t[i] as usize], pos[t[j] as usize]);
            if (a.y - y) * (b.y - y) < 0.0 {
                let s = (y - a.y) / (b.y - a.y);
                let key = (t[i].min(t[j]), t[i].max(t[j]));
                at.insert(key, a + (b - a) * s);
                cut.push(key);
            }
        }
        if cut.len() == 2 {
            next.entry(cut[0]).or_default().push(cut[1]);
            next.entry(cut[1]).or_default().push(cut[0]);
        }
    }
    let mut used = std::collections::BTreeSet::new();
    let mut chains = Vec::new();
    let ends: Vec<Key> = next
        .iter()
        .filter(|(_, n)| n.len() == 1)
        .map(|(k, _)| *k)
        .collect();
    for start in ends
        .into_iter()
        .chain(next.keys().copied().collect::<Vec<_>>())
    {
        if used.contains(&start) {
            continue;
        }
        let mut chain = vec![at[&start]];
        used.insert(start);
        let mut here = start;
        while let Some(&n) = next[&here].iter().find(|k| !used.contains(*k)) {
            used.insert(n);
            chain.push(at[&n]);
            here = n;
        }
        chains.push(chain);
    }
    chains
}

/// Whether segments `a0 a1` and `b0 b1` of the plane xz cross, strictly.
fn cross(a0: Vec3, a1: Vec3, b0: Vec3, b1: Vec3) -> bool {
    let o = |p: Vec3, q: Vec3, r: Vec3| (q.x - p.x) * (r.z - p.z) - (q.z - p.z) * (r.x - p.x);
    let (d1, d2) = (o(b0, b1, a0), o(b0, b1, a1));
    let (d3, d4) = (o(a0, a1, b0), o(a0, a1, b1));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// Sections of the skirt: the front (mesh 3) from the centre to the side, its turns in x,
/// and where it crosses itself or the back (mesh 4) more than 1 mm from the seam.
fn sections(pos: &[Vec3], indices: &[u32], base: &[u32]) {
    for y in (480..=1000).rev().step_by(40) {
        let y = y as f32;
        let front = section(pos, indices, base, 3, y);
        let back = section(pos, indices, base, 4, y);
        let segs = |chains: &[Vec<Vec3>]| -> Vec<(Vec3, Vec3)> {
            chains
                .iter()
                .flat_map(|c| c.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>())
                .collect()
        };
        let (f, b) = (segs(&front), segs(&back));
        let near_seam = |p: Vec3, q: Vec3, r: Vec3, s: Vec3| {
            p.distance(r) < 1.0 || p.distance(s) < 1.0 || q.distance(r) < 1.0 || q.distance(s) < 1.0
        };
        let mut fb = Vec::new();
        for &(p, q) in &f {
            for &(r, s) in &b {
                if cross(p, q, r, s) && !near_seam(p, q, r, s) {
                    fb.push(p);
                }
            }
        }
        let mut ff = 0;
        for i in 0..f.len() {
            for j in i + 2..f.len() {
                if cross(f[i].0, f[i].1, f[j].0, f[j].1) {
                    ff += 1;
                }
            }
        }
        let mut bb = 0;
        for i in 0..b.len() {
            for j in i + 2..b.len() {
                if cross(b[i].0, b[i].1, b[j].0, b[j].1) {
                    bb += 1;
                }
            }
        }
        // The right half of the front, from the centre outwards: where x turns back.
        let mut right: Vec<Vec3> = front
            .iter()
            .flatten()
            .copied()
            .filter(|p| p.x > 0.0)
            .collect();
        right.sort_by(|a, b| a.x.total_cmp(&b.x));
        let turns: usize = front
            .iter()
            .map(|c| {
                c.windows(3)
                    .filter(|w| w[1].x > 100.0 && (w[1].x - w[0].x) * (w[2].x - w[1].x) < 0.0)
                    .count()
            })
            .sum();
        println!(
            "  section y {y}: front {} chains {} pts, back {} chains; front×back {} {:?}, \
             front×front {ff}, back×back {bb}, turns of the front in x past 100: {turns}",
            front.len(),
            front.iter().map(Vec::len).sum::<usize>(),
            back.len(),
            fb.len(),
            fb.iter()
                .take(3)
                .map(|p| format!("{p:.0}"))
                .collect::<Vec<_>>(),
        );
    }
}

/// The lens where the front (mesh 3) and the back (mesh 4) of the right side cross, at height
/// `y`: where they cross (x), how deep the front goes past the back (the farthest front point
/// of the lens from the back), and how much the back stands in front of the front halfway
/// between the crossing and the seam (z of the back less z of the front: > 0 is wrong), mm.
fn lens(pos: &[Vec3], indices: &[u32], base: &[u32], y: f32) -> Option<(f32, f32, f32)> {
    let front = section(pos, indices, base, 3, y);
    let back = section(pos, indices, base, 4, y);
    let segs = |chains: &[Vec<Vec3>]| -> Vec<(Vec3, Vec3)> {
        chains
            .iter()
            .flat_map(|c| c.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>())
            .collect()
    };
    let (f, b) = (segs(&front), segs(&back));
    let near = |p: Vec3, q: Vec3, r: Vec3, s: Vec3| {
        p.distance(r) < 1.0 || p.distance(s) < 1.0 || q.distance(r) < 1.0 || q.distance(s) < 1.0
    };
    let x = f
        .iter()
        .filter(|s| s.0.x > 0.0)
        .flat_map(|&(p, q)| {
            b.iter()
                .filter(move |&&(r, s)| cross(p, q, r, s) && !near(p, q, r, s))
                .map(move |_| p.x)
        })
        .fold(f32::NAN, f32::max);
    if x.is_nan() {
        return None;
    }
    let to_back = |p: Vec3| {
        b.iter()
            .map(|&(r, s)| {
                let d = s - r;
                let t = ((p - r).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0);
                p.distance(r + d * t)
            })
            .fold(f32::MAX, f32::min)
    };
    let depth = f
        .iter()
        .map(|s| s.0)
        .filter(|p| p.x > x)
        .map(to_back)
        .fold(0.0_f32, f32::max);
    let seam = f.iter().map(|s| s.0.x).fold(f32::MIN, f32::max);
    let mid = 0.5 * (x + seam);
    let z_at = |segs: &[(Vec3, Vec3)]| {
        segs.iter()
            .filter(|(p, q)| (p.x - mid) * (q.x - mid) <= 0.0 && p.x != q.x)
            .map(|(p, q)| p.z + (q.z - p.z) * (mid - p.x) / (q.x - p.x))
            .fold(f32::MIN, f32::max)
    };
    Some((x, depth, z_at(&b) - z_at(&f)))
}

fn lens_said(pos: &[Vec3], indices: &[u32], base: &[u32]) -> String {
    let mut out = Vec::new();
    for y in (480..=960).rev().step_by(80) {
        let y = y as f32;
        out.push(match lens(pos, indices, base, y) {
            Some((x, d, w)) => format!("y{y}: x {x:.0} deep {d:.1} back ahead {w:+.1}"),
            None => format!("y{y}: -"),
        });
    }
    out.join(" | ")
}

#[test]
#[ignore = "a probe: prints what it finds"]
fn when_the_sides_cross() {
    for size in [42, 44] {
        let Some(gpu) = gpu_or_skip() else {
            return;
        };
        let mut app = app_sized(gpu, ABITO, PhysicalSize::new(128, 128), size);
        app.set_drape_speed(1.0);
        let engine = app.engine_mut();
        engine.submit(Command::Edit {
            edit: Edit::SetForm { amount: 1.0 },
            gesture: None,
        });
        engine.submit(Command::Edit {
            edit: Edit::SetEase { mm: 5.0 },
            gesture: None,
        });
        engine.settle();
        let mut clock = Clock(0.0);
        app.engine_mut().submit(Command::SetWorn { on: true });
        let mut posed = false;
        for frame in 0..700 {
            clock.frame(&mut app);
            let Some(garment) = app.engine().scene().drape.garment() else {
                continue;
            };
            let indices = garment.indices.clone();
            let base = garment.vertex_base.clone();
            if !posed {
                posed = true;
                let pose: Vec<Vec3> = garment
                    .positions
                    .iter()
                    .map(|p| Vec3::new(p[0], p[1], p[2]))
                    .collect();
                println!("abito {size} pose: {}", lens_said(&pose, &indices, &base));
            }
            let steps = app.cloth_steps();
            if [1, 2, 3, 5, 10, 20, 30, 60, 90, 120, 180, 240, 300, 400, 699].contains(&frame) {
                let pos = positions(&app);
                println!(
                    "abito {size} frame {frame} steps {steps:?} {:?}: {}",
                    app.engine().drape_view().state,
                    lens_said(&pos, &indices, &base)
                );
            }
        }
    }
}

/// Whether segment `p q` passes through triangle `a b c` (Möller–Trumbore, strictly inside).
fn pierces(p: Vec3, q: Vec3, [a, b, c]: [Vec3; 3]) -> bool {
    let d = q - p;
    let (e1, e2) = (b - a, c - a);
    let h = d.cross(e2);
    let det = e1.dot(h);
    if det.abs() < 1e-9 {
        return false;
    }
    let f = 1.0 / det;
    let s = p - a;
    let u = f * s.dot(h);
    let qv = s.cross(e1);
    let v = f * d.dot(qv);
    let t = f * e2.dot(qv);
    u > 0.0 && v > 0.0 && u + v < 1.0 && t > 0.0 && t < 1.0
}

/// The triangles of mesh `ma` and of mesh `mb` that pass through each other, away from the
/// seam (no vertex of one within 1 mm of a vertex of the other): how many of each, and the
/// range of heights.
fn crossing_triangles(
    pos: &[Vec3],
    indices: &[u32],
    base: &[u32],
    ma: usize,
    mb: usize,
) -> (usize, usize, f32, f32) {
    let tris = |m: usize| -> Vec<(usize, [Vec3; 3], Vec3, Vec3)> {
        indices
            .chunks_exact(3)
            .enumerate()
            .filter(|(_, t)| mesh_of(base, t[0]) == m)
            .map(|(i, t)| {
                let p = [0, 1, 2].map(|k| pos[t[k] as usize]);
                (i, p, p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]))
            })
            .collect()
    };
    let (a, b) = (tris(ma), tris(mb));
    let (mut ia, mut ib) = (
        std::collections::BTreeSet::new(),
        std::collections::BTreeSet::new(),
    );
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for &(i, pa, lo_a, hi_a) in &a {
        for &(j, pb, lo_b, hi_b) in &b {
            if lo_a.cmpgt(hi_b).any() || lo_b.cmpgt(hi_a).any() {
                continue;
            }
            if pa.iter().any(|x| pb.iter().any(|y| x.distance(*y) < 1.0)) {
                continue;
            }
            let hit = (0..3).any(|k| pierces(pa[k], pa[(k + 1) % 3], pb))
                || (0..3).any(|k| pierces(pb[k], pb[(k + 1) % 3], pa));
            if hit {
                ia.insert(i);
                ib.insert(j);
                low = low.min(lo_a.y);
                high = high.max(hi_a.y);
            }
        }
    }
    (ia.len(), ib.len(), low, high)
}

#[test]
#[ignore = "a probe: prints what it finds"]
fn how_many_triangles_cross() {
    for size in [42, 44] {
        let Some(gpu) = gpu_or_skip() else {
            return;
        };
        let mut app = app_sized(gpu, ABITO, PhysicalSize::new(128, 128), size);
        app.set_drape_speed(1.0);
        let engine = app.engine_mut();
        engine.submit(Command::Edit {
            edit: Edit::SetForm { amount: 1.0 },
            gesture: None,
        });
        engine.submit(Command::Edit {
            edit: Edit::SetEase { mm: 5.0 },
            gesture: None,
        });
        engine.settle();
        let mut clock = Clock(0.0);
        app.engine_mut().submit(Command::SetWorn { on: true });
        let mut first = None;
        let mut last_steps = 0;
        for _ in 0..1200 {
            clock.frame(&mut app);
            let Some(garment) = app.engine().scene().drape.garment() else {
                continue;
            };
            let (indices, base) = (garment.indices.clone(), garment.vertex_base.clone());
            let (steps, rest) = app.cloth_steps();
            if steps == last_steps && rest.is_none() {
                continue;
            }
            last_steps = steps;
            if first.is_none() || rest.is_some() {
                let pos = positions(&app);
                let right = crossing_triangles(&pos, &indices, &base, 3, 4);
                let left = crossing_triangles(&pos, &indices, &base, 3, 5);
                if first.is_none() && (right.0 + left.0 > 0) {
                    first = Some(steps);
                    println!(
                        "abito {size}: first crossing at step {steps}: right {right:?}, left {left:?}"
                    );
                }
                if rest.is_some() {
                    let (front, back) = (base[4] - base[3], base[5] - base[4]);
                    let count = |m: usize| {
                        indices
                            .chunks_exact(3)
                            .filter(|t| mesh_of(&base, t[0]) == m)
                            .count()
                    };
                    println!(
                        "abito {size} at rest (step {steps}): front×back right {right:?}, left \
                         {left:?} (triangles: front {}, back {}; vertices {front} {back})",
                        count(3),
                        count(4)
                    );
                    // M4-T20c: the two halves of the back, along the centre back seam.
                    println!(
                        "abito {size} at rest: back×back at the centre {:?}",
                        crossing_triangles(&pos, &indices, &base, 4, 5)
                    );
                    break;
                }
            }
        }
    }
}

/// The exact count of the crossings (AC-T01, AC-D9: `mou_sim::cross`, welded classes left
/// out) on the pose and at rest, with its first step: pairs of triangles, and per two
/// meshes the pairs and the triangles of each (to read next to the `f32` count above).
#[test]
#[ignore = "a probe: prints what it finds"]
fn exact_crossings() {
    use mou_sim::cross::{CrossWork, crossings, weld_classes};
    for size in [42, 44] {
        let Some(gpu) = gpu_or_skip() else {
            return;
        };
        let mut app = app_sized(gpu, ABITO, PhysicalSize::new(128, 128), size);
        app.set_drape_speed(1.0);
        let engine = app.engine_mut();
        engine.submit(Command::Edit {
            edit: Edit::SetForm { amount: 1.0 },
            gesture: None,
        });
        engine.submit(Command::Edit {
            edit: Edit::SetEase { mm: 5.0 },
            gesture: None,
        });
        engine.settle();
        let mut clock = Clock(0.0);
        app.engine_mut().submit(Command::SetWorn { on: true });
        let (mut weld, mut work) = (Vec::new(), CrossWork::new());
        let mut first = None;
        let mut last_steps = u32::MAX;
        for _ in 0..1200 {
            clock.frame(&mut app);
            let Some(garment) = app.engine().scene().drape.garment() else {
                continue;
            };
            let (indices, base) = (garment.indices.clone(), garment.vertex_base.clone());
            if weld.is_empty() {
                weld_classes(garment.positions.len(), &garment.links, &mut weld);
                let pose = crossings(&garment.positions, &indices, &weld, &mut work);
                println!(
                    "abito {size} pose: {} triangles, {pose:?} {}",
                    indices.len() / 3,
                    by_mesh(&garment.positions, &indices, &base, &weld, &mut work)
                );
            }
            let (steps, rest) = app.cloth_steps();
            if steps == last_steps && rest.is_none() {
                continue;
            }
            last_steps = steps;
            if first.is_some() && rest.is_none() {
                continue;
            }
            let pos: Vec<[f32; 4]> = positions(&app)
                .iter()
                .map(|p| [p.x, p.y, p.z, 1.0])
                .collect();
            let now = crossings(&pos, &indices, &weld, &mut work);
            if first.is_none() && now.pairs > 0 {
                first = Some(steps);
                println!(
                    "abito {size}: first crossing at step {steps}: {now:?} {}",
                    by_mesh(&pos, &indices, &base, &weld, &mut work)
                );
            }
            if rest.is_some() {
                println!(
                    "abito {size} at rest (step {steps}): {now:?} {}",
                    by_mesh(&pos, &indices, &base, &weld, &mut work)
                );
                break;
            }
        }
    }
}

/// Per two meshes, the pairs of triangles that cross and how many triangles of each: the
/// tally of [`exact_crossings`].
fn by_mesh(
    pos: &[[f32; 4]],
    indices: &[u32],
    base: &[u32],
    weld: &[u32],
    work: &mut mou_sim::cross::CrossWork,
) -> String {
    type Tally = (u32, BTreeSet<u32>, BTreeSet<u32>);
    let mut pairs: BTreeMap<(usize, usize), Tally> = BTreeMap::new();
    mou_sim::cross::crossings_each(pos, indices, weld, work, |t, u| {
        let (mt, mu) = (
            mesh_of(base, indices[3 * t as usize]),
            mesh_of(base, indices[3 * u as usize]),
        );
        let ((ma, ta), (mb, tb)) = if mt <= mu {
            ((mt, t), (mu, u))
        } else {
            ((mu, u), (mt, t))
        };
        let e = pairs.entry((ma, mb)).or_default();
        e.0 += 1;
        e.1.insert(ta);
        e.2.insert(tb);
    });
    pairs
        .iter()
        .map(|((a, b), (n, ta, tb))| {
            format!(
                "m{a}×m{b}: {n} pairs, {} + {} triangles",
                ta.len(),
                tb.len()
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}
