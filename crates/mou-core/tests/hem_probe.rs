//! The free border of a garment worn, seen from above (M8, `docs/plans/ruota-note.md`, "L'ansa al
//! fianco dell'abito", and `docs/plans/M8.md`, "Lo spacco fermo"): a measure that prints, held by
//! nothing.
//!
//! Per size, once still: the crossings; the vertices, triangles, colours and hinges of the
//! lattice; the gap of a slit at the hem (between the two lowest
//! corners of the border); how much of the border goes backwards around the axis of the body
//! (`FOLDED`: a hem that folds over itself, and the two sides of a slit) and where its longest
//! runs start; the tightest hairpin (two points 40 to 160 mm apart along the border, how near);
//! the sharpest turn over four segments.
//!
//! ```text
//! cargo test -p mou-core --features gpu --test hem_probe -- --ignored --nocapture
//! ```
//!
//! `P_GARMENT=guidata` the guided skirt and the slit on its centre back, not the dress and
//! its side; `ruota` the wheel skirt, or the folder of any garment of `tests/golden`; `P_SLIT=0` no slit, or its length in mm (200); `P_SIZES=38,44`; `P_FABRIC=seta`
//! or `jeans`; `P_NOTOUCH=1` no contact of cloth on cloth; `P_FRAMES=1,10,20` the same
//! measures at those frames of the fall; `P_SEAM=1` the side seam of the dress on the paper
//! and worn, and per piece its area, how the cloth beside the seam is stretched and which way
//! the diagonals of the lattice go there; `P_CHAIN=<prefix>` writes the border in order (`x y z piece vertex` a line);
//! `P_MOVERS=40,300` at those frames the six fastest
//! vertices (the velocities read back: a vertex that jumps between two points every substep
//! does not move from one frame to the next) and the eight that moved most in the frame;
//! `P_DUMP=<folder>` the images as BMPs; `P_VERBOSE=1` the sharpest corners. Without a GPU
//! adapter it prints why and passes.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(
    clippy::cast_precision_loss,
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::format_push_string
)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;

use std::collections::HashMap;

use drape_app::{Clock, GIVE_UP, app_sized, gpu_or_skip, positions};
use glam::{Vec2, Vec3};
use mou_core::{
    ClosureFrom, Command, CurveId, DrapeState, Edit, FabricPreset, GestureId, Slit, ViewPreset,
};
use mou_render::PhysicalSize;
use mou_sim::cross::{CrossWork, crossings, weld_classes};
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, shot, write_bmp};

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
const GUIDATA: &str = include_str!("../../../tests/golden/gonna-guidata/project.json");
const RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

#[test]
#[ignore = "a measure that prints: up to nine falls"]
fn probe() {
    let sizes: Vec<u32> = env("P_SIZES").map_or_else(
        || (38..=54).step_by(2).collect(),
        |s| s.split(',').map(|x| x.parse().unwrap()).collect(),
    );
    let slit_mm: f64 = env("P_SLIT").map_or(200.0, |s| s.parse().unwrap());
    let which = env("P_GARMENT").unwrap_or_else(|| "abito".into());
    let other = std::fs::read_to_string(format!(
        "{}/../../tests/golden/{which}/project.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap_or_default();
    let (json, curve, view) = if !["abito", "ruota", "guidata"].contains(&which.as_str()) {
        (other.as_str(), CurveId::CENTRE_BACK, ViewPreset::Left)
    } else if which == "abito" {
        (ABITO, CurveId(14), ViewPreset::Left)
    } else if which == "ruota" {
        (RUOTA, CurveId::CENTRE_BACK, ViewPreset::Left)
    } else {
        (GUIDATA, CurveId::CENTRE_BACK, ViewPreset::Back)
    };
    let fabric = match env("P_FABRIC").as_deref() {
        Some("seta") => FabricPreset::Seta,
        Some("jeans") => FabricPreset::Jeans,
        _ => FabricPreset::Tela,
    };
    let dump = env("P_DUMP");
    let verbose = env("P_VERBOSE").is_some();
    for size in sizes {
        let Some(gpu) = gpu_or_skip() else { return };
        let mut app = app_sized(gpu, json, PhysicalSize::new(WIDTH, HEIGHT), size);
        app.set_drape_speed(4.0);
        if env("P_NOTOUCH").is_some() {
            app.set_drape_touch(false);
        }
        let engine = app.engine_mut();
        engine.submit(Command::Edit {
            edit: Edit::SetFabric { fabric },
            gesture: Some(GestureId(1)),
        });
        engine.submit(Command::SetWorn { on: true });
        engine.settle();
        if slit_mm > 0.0 {
            let slit = Some(Slit {
                from: ClosureFrom::End,
                mm: slit_mm,
            });
            let engine = app.engine_mut();
            engine.submit(Command::Edit {
                edit: Edit::SetSlit { curve, slit },
                gesture: None,
            });
            engine.settle();
        }
        let mut clock = Clock(0.0);
        let mut still = false;
        let frames: Vec<u32> = env("P_FRAMES")
            .map(|s| s.split(',').map(|x| x.parse().unwrap()).collect())
            .unwrap_or_default();
        let movers: Vec<u32> = env("P_MOVERS")
            .map(|s| s.split(',').map(|x| x.parse().unwrap()).collect())
            .unwrap_or_default();
        let mut before: Vec<Vec3> = Vec::new();
        for frame in 0..GIVE_UP {
            if movers.contains(&(frame + 1)) {
                before = positions(&app);
            }
            clock.frame(&mut app);
            if movers.contains(&frame) && !before.is_empty() {
                moving(&app, &before, frame);
            }
            if frames.contains(&frame) {
                println!("frame {frame}");
                measure(
                    &app,
                    &format!("{which} {size} frame {frame}"),
                    false,
                    env("P_CHAIN").map(|p| format!("{p}-{size}-f{frame}.txt")),
                );
            }
            if app.engine().drape_view().state == (DrapeState::Still {}) {
                still = true;
                break;
            }
        }
        println!(
            "{which} {size} {fabric:?} slit {slit_mm}: still {still}, steps {:?}, given up {}",
            app.cloth_steps().1,
            app.cloth_given_up()
        );
        measure(
            &app,
            "",
            verbose,
            env("P_CHAIN").map(|p| format!("{p}-{size}.txt")),
        );
        if let Some(dir) = &dump {
            let key = format!("{which}-{size}-{slit_mm}");
            for (from, eye) in [
                ("intero", Eye::of(view)),
                ("vicino", Eye::near(view, 3.2, [0.5, 0.78])),
            ] {
                let pixels = shot(&mut app, &mut clock, eye, BODY_GREY);
                write_bmp(&format!("{dir}/{key}-{from}.bmp"), &pixels);
            }
        }
    }
}

fn measure(app: &mou_core::App, tag: &str, verbose: bool, chain_to: Option<String>) {
    let pos = positions(app);
    let garment = app.engine().scene().drape.garment().expect("worn").clone();
    let n = garment.vertex_count();
    let mut weld = Vec::new();
    weld_classes(n, &garment.links, &mut weld);
    let at: Vec<[f32; 4]> = pos.iter().map(|p| p.extend(0.0).to_array()).collect();
    let crossed = crossings(&at, &garment.indices, &weld, &mut CrossWork::new()).pairs;
    // Border edges of the welded mesh.
    let mut count: HashMap<(u32, u32), (u32, u32, u32)> = HashMap::new();
    for t in garment.indices.as_chunks::<3>().0 {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let (wa, wb) = (weld[a as usize], weld[b as usize]);
            let key = (wa.min(wb), wa.max(wb));
            let e = count.entry(key).or_insert((0, a, b));
            e.0 += 1;
        }
    }
    // Per welded class, its border neighbours (class, own vertex, other vertex).
    let mut next: HashMap<u32, Vec<(u32, u32, u32)>> = HashMap::new();
    for (&(wa, wb), &(c, a, b)) in &count {
        if c == 1 {
            let (a, b) = if weld[a as usize] == wa {
                (a, b)
            } else {
                (b, a)
            };
            next.entry(wa).or_default().push((wb, a, b));
            next.entry(wb).or_default().push((wa, b, a));
        }
    }
    let low = pos.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    let uv = |v: u32| Vec2::from_array(garment.rest[v as usize].uv);
    let piece = |v: u32| garment.rest[v as usize].piece;
    let mut worst: Vec<(f32, f32, Vec3, u32, f32)> = Vec::new();
    for (&w, around) in &next {
        if around.len() != 2 {
            continue;
        }
        let (p, n2) = (around[0], around[1]);
        let (here, before, after) = (pos[p.1 as usize], pos[p.2 as usize], pos[n2.2 as usize]);
        let _ = w;
        let turn = (here - before).angle_between(after - here).to_degrees();
        // The rest turn, when the three are of one piece and the same vertex.
        let rest = if p.1 == n2.1 {
            (uv(p.1) - uv(p.2))
                .angle_to(uv(n2.2) - uv(p.1))
                .abs()
                .to_degrees()
        } else {
            f32::NAN
        };
        let chord = before.distance(after);
        worst.push((turn, rest, here, piece(p.1), chord));
    }
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    let hem: Vec<_> = worst.iter().filter(|w| w.2.y < low + 260.0).collect();
    // The gap of a slit at the hem: between the two lowest corners of the border.
    let mut corners: Vec<_> = worst
        .iter()
        .filter(|w| w.1 > 60.0 && w.1 < 120.0 && w.2.y < low + 80.0)
        .collect();
    corners.sort_by(|a, b| a.2.y.total_cmp(&b.2.y));
    let gap = if corners.len() >= 2 {
        corners[0].2.distance(corners[1].2)
    } else {
        f32::NAN
    };
    println!("   {tag} cross {crossed}, low {low:.0}, gap at the hem {gap:.1} mm");
    println!(
        "   LATTICE {} vertices, {} triangles in {} colours, {} hinges",
        n,
        garment.indices.len() / 3,
        garment.tri_colors.len().saturating_sub(1),
        garment.hinges.len(),
    );
    for w in hem.iter().take(if verbose { 14 } else { 5 }) {
        println!(
            "   turn {:6.1} rest {:6.1} at ({:7.1} {:7.1} {:7.1}) piece {} chord {:.1}",
            w.0, w.1, w.2.x, w.2.y, w.2.z, w.3, w.4
        );
    }
    if env("P_SEAM").is_some() {
        // The seam between pieces 2 and 3 on the side x > 0: its two edges on the paper.
        let mut side: Vec<(u32, u32)> = garment
            .links
            .iter()
            .filter(|l| l.rest1 == 0.0)
            .map(|l| {
                if piece(l.a) == 2 {
                    (l.a, l.b)
                } else {
                    (l.b, l.a)
                }
            })
            .filter(|&(a, b)| piece(a) == 2 && piece(b) == 3 && pos[a as usize].x > 0.0)
            .collect();
        side.sort_by(|p, q| pos[q.0 as usize].y.total_cmp(&pos[p.0 as usize].y));
        for (name, pick) in [("front", 0), ("back", 1)] {
            let line: Vec<Vec2> = side
                .iter()
                .map(|s| uv(if pick == 0 { s.0 } else { s.1 }))
                .collect();
            let (a, b) = (line[0], line[line.len() - 1]);
            let chord = (b - a).normalize();
            let len: f32 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
            let sag: Vec<String> = line
                .iter()
                .step_by(3)
                .map(|p| format!("{:.0}", (*p - a).perp_dot(chord)))
                .collect();
            println!(
                "   SEAM {name}: {} vertices, {len:.0} mm long, chord {:.0}, chord to the warp {:.0} deg, off the chord: {}",
                line.len(),
                a.distance(b),
                chord.y.abs().acos().to_degrees(),
                sag.join(" ")
            );
        }
        let path: Vec<String> = side
            .iter()
            .step_by(3)
            .map(|s| pos[s.0 as usize])
            .map(|p| format!("({:.0} {:.0} {:.0})", p.x, p.y, p.z))
            .collect();
        println!("   SEAM worn: {}", path.join(" "));
        // How the cloth beside the seam gives, piece by piece: the stretch along the seam
        // and across it, from the gradient of every triangle within 40 mm of it on the paper;
        // the weight of each piece (its area); which way the diagonals of the lattice go.
        for (name, id, pick) in [("front", 2_u32, 0), ("back", 3, 1)] {
            let line: Vec<Vec2> = side
                .iter()
                .map(|s| uv(if pick == 0 { s.0 } else { s.1 }))
                .collect();
            let (a, b) = (line[0], line[line.len() - 1]);
            let along = (b - a).normalize();
            let across = along.perp();
            let (mut area, mut near, mut sum) = (0.0_f32, 0.0_f32, [0.0_f32; 3]);
            let mut diagonal = [0_u32; 2];
            for t in garment.indices.as_chunks::<3>().0 {
                if piece(t[0]) != id {
                    continue;
                }
                let (p, x) = (t.map(uv), t.map(|v| pos[v as usize]));
                let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
                let det = e1.perp_dot(e2);
                area += det.abs() / 2.0;
                let mid = (p[0] + p[1] + p[2]) / 3.0;
                let along_mm = (mid - a).dot(along);
                let off = (mid - a).dot(across).abs();
                let here = (x[0].x + x[1].x + x[2].x) > 0.0;
                if !here || off > 40.0 || along_mm < 0.0 || along_mm > a.distance(b) {
                    continue;
                }
                // F d for a direction d of the paper: d = s e1 + t e2.
                let stretch = |d: Vec2| {
                    let (s, t) = (d.perp_dot(e2) / det, e1.perp_dot(d) / det);
                    ((x[1] - x[0]) * s + (x[2] - x[0]) * t).length()
                };
                let w = det.abs() / 2.0;
                near += w;
                sum[0] += w * stretch(along);
                sum[1] += w * stretch(across);
                sum[2] += w * stretch(Vec2::Y);
                for k in 0..3 {
                    let e = p[(k + 1) % 3] - p[k];
                    if e.x.abs() > 1.0 && e.y.abs() > 1.0 {
                        diagonal[usize::from(e.dot(along).abs() > e.dot(across).abs())] += 1;
                    }
                }
            }
            println!(
                "   CLOTH {name}: area {:.0} cm2; within 40 mm of the seam ({:.0} cm2): stretch along it {:.4}, across it {:.4}, along the warp {:.4}; diagonals across the seam {}, along it {}",
                area / 100.0,
                near / 100.0,
                sum[0] / near,
                sum[1] / near,
                sum[2] / near,
                diagonal[0],
                diagonal[1],
            );
        }
    }
    // The border walked in order from its lowest class.
    let start = next
        .iter()
        .filter(|(_, a)| a.len() == 2)
        .min_by(|a, b| {
            pos[a.1[0].1 as usize]
                .y
                .total_cmp(&pos[b.1[0].1 as usize].y)
        })
        .map(|(&w, _)| w)
        .expect("a border");
    let mut chain: Vec<(u32, Vec3)> = Vec::new();
    let (mut prev, mut here) = (u32::MAX, start);
    loop {
        let around = &next[&here];
        chain.push((around[0].1, pos[around[0].1 as usize]));
        let Some(step) = around.iter().find(|s| s.0 != prev) else {
            break;
        };
        (prev, here) = (here, step.0);
        if here == start || chain.len() > 5000 || next[&here].len() != 2 {
            break;
        }
    }
    let m = chain.len();
    let mut arc = vec![0.0_f32; m + 1];
    for k in 0..m {
        arc[k + 1] = arc[k] + chain[k].1.distance(chain[(k + 1) % m].1);
    }
    let total = arc[m];
    // The tightest hairpin: two points of the border 40-160 mm apart along it, how near.
    let mut pinch = (f32::MAX, 0, 0, 0.0);
    let mut back = (0.0_f32, 0);
    for i in 0..m {
        for j in 0..m {
            let along = (arc[j] - arc[i]).rem_euclid(total);
            if (40.0..=160.0).contains(&along) {
                let d = chain[i].1.distance(chain[j].1);
                if d / along < pinch.0 {
                    pinch = (d / along, i, j, d);
                }
            }
        }
        let (a, b, c, d) = (
            chain[(i + m - 2) % m].1,
            chain[(i + m - 1) % m].1,
            chain[(i + 1) % m].1,
            chain[(i + 2) % m].1,
        );
        let turn = (b - a).angle_between(d - c).to_degrees();
        if turn > back.0 && chain[i].1.y < low + 60.0 {
            back = (turn, i);
        }
    }
    // Folded over: the length of border that goes backwards around the axis of the body.
    let zc = chain.iter().map(|c| c.1.z).sum::<f32>() / m as f32;
    let theta = |p: Vec3| (p.z - zc).atan2(p.x);
    let (mut fwd, mut bwd) = (0.0_f32, 0.0_f32);
    let mut runs: Vec<(f32, Vec3)> = Vec::new();
    let mut run = (0.0_f32, Vec3::ZERO, 0.0_f32);
    for k in 0..m {
        let (a, b) = (chain[k].1, chain[(k + 1) % m].1);
        let mut d = theta(b) - theta(a);
        d -= std::f32::consts::TAU * (d / std::f32::consts::TAU).round();
        if d >= 0.0 {
            fwd += a.distance(b);
        } else {
            bwd += a.distance(b);
        }
        if run.0 != 0.0 && (d >= 0.0) != (run.2 >= 0.0) {
            runs.push((run.0 * run.2.signum(), run.1));
            run = (0.0, Vec3::ZERO, 0.0);
        }
        if run.0 == 0.0 {
            run.1 = a;
            run.2 = d;
        }
        run.0 += a.distance(b);
    }
    runs.push((run.0 * run.2.signum(), run.1));
    let sign = if fwd >= bwd { 1.0 } else { -1.0 };
    let mut back_runs: Vec<_> = runs.iter().filter(|r| r.0 * sign < 0.0).collect();
    back_runs.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
    let text: Vec<String> = back_runs
        .iter()
        .take(4)
        .map(|r| {
            format!(
                "{:.0} mm from ({:.0} {:.0} {:.0})",
                r.0.abs(),
                r.1.x,
                r.1.y,
                r.1.z
            )
        })
        .collect();
    println!(
        "   FOLDED {:.0} mm backwards in all; longest: {}",
        fwd.min(bwd),
        text.join("; ")
    );
    println!(
        "   border {m} vertices {total:.0} mm; pinch ratio {:.2} ({:.1} mm across) at ({:.0} {:.0} {:.0}); turn over 4 segments {:.0} deg at ({:.0} {:.0} {:.0})",
        pinch.0,
        pinch.3,
        chain[pinch.1].1.x,
        chain[pinch.1].1.y,
        chain[pinch.1].1.z,
        back.0,
        chain[back.1].1.x,
        chain[back.1].1.y,
        chain[back.1].1.z,
    );
    if let Some(path) = chain_to {
        let mut text = String::new();
        for &(v, p) in &chain {
            text += &format!("{} {} {} {} {v}\n", p.x, p.y, p.z, piece(v));
        }
        std::fs::write(path, text).expect("written");
    }
    if verbose {
        for k in 0..17 {
            let (v, p) = chain[(back.1 + m + k - 8) % m];
            println!(
                "      {:7.1} {:7.1} {:7.1} piece {} v {v}",
                p.x,
                p.y,
                p.z,
                piece(v)
            );
        }
    }
}

/// The vertices that moved most in the last frame: how far, where, of which piece, whether
/// sewn and whether on the border of their piece.
fn moving(app: &mou_core::App, before: &[Vec3], frame: u32) {
    let pos = positions(app);
    let garment = app.engine().scene().drape.garment().expect("worn");
    let mut sewn = vec![false; pos.len()];
    for l in &garment.links {
        sewn[l.a as usize] = true;
        sewn[l.b as usize] = true;
    }
    let mut sides: HashMap<(u32, u32), u32> = HashMap::new();
    for t in garment.indices.as_chunks::<3>().0 {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *sides.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let mut border = vec![false; pos.len()];
    for (&(a, b), &n) in &sides {
        if n == 1 {
            border[a as usize] = true;
            border[b as usize] = true;
        }
    }
    let speed = velocities(app);
    let mut fast: Vec<(f32, usize)> = speed.iter().map(|v| v.length()).zip(0..).collect();
    fast.sort_by(|a, b| b.0.total_cmp(&a.0));
    for &(mm_s, v) in fast.iter().take(6) {
        let (p, w) = (pos[v], speed[v]);
        println!(
            "   FAST {mm_s:.1} mm/s along ({:.2} {:.2} {:.2}) at ({:.1} {:.1} {:.1}) piece {} vertex {v} sewn {} border {}",
            w.x / mm_s,
            w.y / mm_s,
            w.z / mm_s,
            p.x,
            p.y,
            p.z,
            garment.rest[v].piece,
            sewn[v],
            border[v]
        );
        // The field of the skin there, and the cloth round it that is not its neighbour.
        if let Some(field) = app.engine().scene().drape.field() {
            let (d, n) = field.sample_slope(p);
            let mut near: Vec<(f32, usize)> = pos
                .iter()
                .enumerate()
                .filter(|&(u, q)| u != v && q.distance(p) < 12.0)
                .map(|(u, q)| (q.distance(p), u))
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            let said: Vec<String> = near
                .iter()
                .take(6)
                .map(|&(d, u)| {
                    let edge = |w: usize| u32::try_from(w).expect("a vertex");
                    let joined = sides.contains_key(&(edge(u.min(v)), edge(u.max(v))));
                    let (a, b) = (garment.rest[u].uv, garment.rest[v].uv);
                    let paper = (a[0] - b[0]).hypot(a[1] - b[1]);
                    format!(
                        "v{u} {d:.1} mm ({}, {paper:.0} on paper, piece {})",
                        if joined { "edge" } else { "no edge" },
                        garment.rest[u].piece
                    )
                })
                .collect();
            println!(
                "        field {d:.3} mm, slope ({:.2} {:.2} {:.2}); near: {}",
                n.x,
                n.y,
                n.z,
                said.join("; ")
            );
        }
    }
    let mut moved: Vec<(f32, usize)> = pos
        .iter()
        .zip(before)
        .map(|(p, q)| p.distance(*q))
        .enumerate()
        .map(|(v, d)| (d, v))
        .collect();
    moved.sort_by(|a, b| b.0.total_cmp(&a.0));
    let over = moved.iter().filter(|m| m.0 > 0.02).count();
    println!(
        "frame {frame}: {over} vertices moved over 0.02 mm; steps {:?}",
        app.cloth_steps()
    );
    for &(d, v) in moved.iter().take(8) {
        let p = pos[v];
        println!(
            "   MOVED {d:.3} mm at ({:.0} {:.0} {:.0}) piece {} vertex {v} sewn {} border {}",
            p.x, p.y, p.z, garment.rest[v].piece, sewn[v], border[v]
        );
    }
}

/// The velocities of the garment of `app`, mm/s, read back from the GPU.
fn velocities(app: &mou_core::App) -> Vec<Vec3> {
    use mou_render::wgpu;
    let gpu = app.gpu();
    let cloth = app.cloth().expect("the device simulates");
    let buffer = cloth
        .work(mou_sim::gpu::state::Work::Vel)
        .expect("a garment");
    let bytes = u64::from(cloth.vertex_count()) * 16;
    let staging = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test.velocities"),
        size: bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, bytes);
    gpu.queue.submit([encoder.finish()]);
    staging.map_async(wgpu::MapMode::Read, .., |r| r.expect("mapped"));
    drape_app::wait(gpu);
    let data = staging.get_mapped_range(..).expect("mapped").to_vec();
    let float = |at: usize| f32::from_le_bytes(data[at..at + 4].try_into().expect("four"));
    (0..data.len() / 16)
        .map(|v| Vec3::new(float(16 * v), float(16 * v + 4), float(16 * v + 8)))
        .collect()
}
