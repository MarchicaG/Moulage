//! How the cloth folds along its seams, its hems and its zip (M8, "rigidezza", D175): a
//! measure that prints, held by nothing, and the images to look at.
//!
//! For the dress, the trousers, the wheel skirt, the skirt with darts and the bodice with a
//! long sleeve at size 44, in Tela, Seta and Jeans, worn
//! in the product until still:
//!
//! - **across the seams**: the angle between the two triangles on the two sides of every
//!   sewn pair of edges, 0° where the cloth goes straight on (those along a zip apart);
//! - **the hinges** of the cloth by where they are: within a step of a seam, of a hem, of a
//!   zip, and the rest (with `DRAPE_STIFF` those across the seams are among them);
//! - **the zip**: how far its line leaves the chord between its ends and how much it turns;
//! - **the hem**: how many waves it makes around the body and how deep (a rough count: the
//!   plan below says it better).
//!
//! ```text
//! MOU_STIFF_DUMP=<folder> cargo test -p mou-core --release --test stiff_probe -- --ignored --nocapture
//! ```
//!
//! `MOU_STIFF_DUMP` writes, per garment and fabric, five views as BMPs and `pianta`: the
//! garment from above, 1 px a mm, the hem black, the seams blue, the zip red.
//! `MOU_ONLY="gonna-ruota seta"` runs the cases whose name has that in it;
//! `MOU_STIFF_WHERE=1` prints every fold over 100° inside a piece and 150° across a seam.
//! The garment of before is `DRAPE_STIFF = false` in `scene/drape.rs`; the pairs before and
//! after of 2026-12-23 are in `out/prove/M8/rigidezza/` (not in git).
//!
//! Without a GPU adapter the test prints a warning and passes, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;

use std::collections::HashMap;
use std::fmt::Write as _;

use drape_app::{Clock, GIVE_UP, app_sized, gpu_or_skip, positions};
use glam::Vec3;
use mou_core::scene::trim::{HEM, REACH_MM, SEAM_A, SEAM_B, TrimVertex};
use mou_core::scene::worn_zip::{WornZips, ZIP_REACH_MM};
use mou_core::{App, Command, DrapeState, Edit, FabricPreset, GestureId, ViewPreset};
use mou_render::PhysicalSize;
use mou_sim::cross::{CrossWork, crossings, weld_classes};
use mou_sim::pack::Garment;
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, shot, write_bmp};

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
const PANTALONI: &str = include_str!("../../../tests/golden/pantaloni/project.json");
const GONNA_RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");
const GONNA_PIEGA: &str = include_str!("../../../tests/golden/gonna-piega/project.json");
const MANICA_LUNGA: &str = include_str!("../../../tests/golden/corpetto-manica-lunga/project.json");

/// A hinge, or a vertex, is "by" a line within this, mm: one step of the lattice.
const NEAR_MM: f32 = 15.0;
/// A wave of the hem is at least this deep, mm.
const WAVE_MM: f32 = 4.0;

/// Mean, 90th percentile and largest of `values`; zeros of none.
fn spread(values: &mut [f32]) -> (f32, f32, f32) {
    if values.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    values.sort_by(f32::total_cmp);
    let mean = values.iter().sum::<f32>() / values.len() as f32;
    (
        mean,
        values[(values.len() * 9 / 10).min(values.len() - 1)],
        values[values.len() - 1],
    )
}

/// The angle between the triangle `a b c` and the triangle on the other side of the same
/// edge, `a2 b2 d`, degrees: 0 where they are flat, 180 folded back.
fn fold(pos: &[Vec3], [a, b, c]: [u32; 3], [a2, b2, d]: [u32; 3]) -> f32 {
    let at = |v: u32| pos[v as usize];
    let n0 = (at(b) - at(a)).cross(at(c) - at(a));
    let n1 = (at(d) - at(a2)).cross(at(b2) - at(a2));
    n0.cross(n1).length().atan2(n0.dot(n1)).to_degrees()
}

/// How far vertex `v` is from the nearest seam, hem and zip, mm; `f32::MAX` for none.
fn near(trim: &[TrimVertex], zips: &WornZips, v: u32) -> [f32; 3] {
    let far = |closeness: f32, reach: f32| {
        if closeness > 0.0 {
            reach - closeness
        } else {
            f32::MAX
        }
    };
    let t = trim[v as usize][0];
    let zip = zips.vertices.get(v as usize).map_or(f32::MAX, |z| {
        // Within the length of the zip, not where the seam goes on sewn.
        if z[1] >= 0.0 && z[2] >= 0.0 {
            far(z[0], ZIP_REACH_MM)
        } else {
            f32::MAX
        }
    });
    [
        far(t[SEAM_A].max(t[SEAM_B]), REACH_MM),
        far(t[HEM], REACH_MM),
        zip,
    ]
}

/// The garment at rest as the measures read it.
struct Rest<'a> {
    garment: &'a Garment,
    trim: &'a [TrimVertex],
    zips: &'a WornZips,
    /// How many of the links of the garment are seam pairs.
    pairs: u32,
    pos: &'a [Vec3],
}

impl Rest<'_> {
    fn near(&self, v: u32) -> [f32; 3] {
        near(self.trim, self.zips, v)
    }
}

/// One line of numbers: how many, the mean, the 90th percentile and the largest.
fn say(said: &mut String, what: &str, values: &mut [f32]) {
    let (mean, p90, max) = spread(values);
    let _ = writeln!(
        said,
        "  {what}: {} of them, mean {mean:.1}°, 90% {p90:.1}°, max {max:.1}°",
        values.len()
    );
}

/// The hinges, by where their edge is.
fn hinges(rest: &Rest<'_>, where_: bool, said: &mut String) {
    let mut by: [Vec<f32>; 4] = Default::default();
    for h in &rest.garment.hinges {
        let [a, b, c, d] = h.v;
        let angle = fold(rest.pos, [a, b, c], [a, b, d]);
        let (na, nb) = (rest.near(a), rest.near(b));
        let mean = |k: usize| f32::midpoint(na[k].min(1e6), nb[k].min(1e6));
        let class = if mean(2) < NEAR_MM {
            2
        } else if mean(1) < NEAR_MM {
            1
        } else if mean(0) < NEAR_MM {
            0
        } else {
            3
        };
        if where_ && angle > 100.0 {
            let at = |v: u32| rest.pos[v as usize];
            println!(
                "    hinge {angle:.0}° class {class}: a {a} {:.0} b {b} {:.0} c {c} {:.0} d {d} {:.0} near {na:?}",
                at(a),
                at(b),
                at(c),
                at(d)
            );
        }
        by[class].push(angle);
    }
    let names = [
        "hinges by a seam",
        "hinges by a hem",
        "hinges by a zip",
        "hinges elsewhere",
    ];
    for (name, values) in names.iter().zip(&mut by) {
        say(said, name, values);
    }
}

/// Across the seams: the border edges of the meshes, and the pairs that sew them.
fn seams(rest: &Rest<'_>, where_: bool, said: &mut String) {
    let garment = rest.garment;
    let mut sides: HashMap<[u32; 2], (u32, u32)> = HashMap::new();
    for t in garment.indices.as_chunks::<3>().0 {
        for c in 0..3 {
            let (i, j, k) = (t[c], t[(c + 1) % 3], t[(c + 2) % 3]);
            let e = sides.entry([i.min(j), i.max(j)]).or_insert((k, 0));
            e.1 += 1;
        }
    }
    sides.retain(|_, s| s.1 == 1);
    let mut sewn_to: HashMap<u32, Vec<u32>> = HashMap::new();
    for (link, &source) in garment.links.iter().zip(&garment.link_source) {
        if source < rest.pairs {
            sewn_to.entry(link.a).or_default().push(link.b);
            sewn_to.entry(link.b).or_default().push(link.a);
        }
    }
    let (mut sewn, mut zipped) = (Vec::new(), Vec::new());
    for (&[a, b], &(c, _)) in &sides {
        let (Some(to_a), Some(to_b)) = (sewn_to.get(&a), sewn_to.get(&b)) else {
            continue;
        };
        for (&a2, &b2) in to_a
            .iter()
            .flat_map(|a2| to_b.iter().map(move |b2| (a2, b2)))
        {
            let other = [a2.min(b2), a2.max(b2)];
            // Each pair of edges once.
            let Some(&(d, _)) = sides.get(&other).filter(|_| [a, b] < other) else {
                continue;
            };
            let angle = fold(rest.pos, [a, b, c], [a2, b2, d]);
            if where_ && angle > 150.0 {
                let at = |v: u32| rest.pos[v as usize];
                println!(
                    "    {angle:.0}° a {a} {:.0} b {b} {:.0} c {c} {:.0} | a2 {a2} {:.0} b2 {b2} {:.0} d {d} {:.0}",
                    at(a),
                    at(b),
                    at(c),
                    at(a2),
                    at(b2),
                    at(d)
                );
            }
            if rest.near(a)[2] < 1.0 && rest.near(b)[2] < 1.0 {
                zipped.push(angle);
            } else {
                sewn.push(angle);
            }
        }
    }
    say(said, "across the seams", &mut sewn);
    say(said, "across the zip", &mut zipped);
}

/// The line of the zip: one side, in its order.
fn zip_line(rest: &Rest<'_>, said: &mut String) {
    let mut line: Vec<(f32, Vec3)> = rest
        .zips
        .vertices
        .iter()
        .enumerate()
        .filter(|(_, z)| z[0] > ZIP_REACH_MM - 0.5 && z[1] >= 0.0 && z[2] >= 0.0 && z[3] > 0.0)
        .map(|(v, z)| (z[1], rest.pos[v]))
        .collect();
    line.sort_by(|a, b| a.0.total_cmp(&b.0));
    line.dedup_by(|a, b| (a.0 - b.0).abs() < 1.0);
    if line.len() < 3 {
        said.push_str("  zip: none\n");
        return;
    }
    let (first, last) = (line[0].1, line[line.len() - 1].1);
    let chord = (last - first).normalize();
    let off = line
        .iter()
        .map(|&(_, p)| ((p - first) - chord * (p - first).dot(chord)).length())
        .fold(0.0_f32, f32::max);
    let (mut turned, mut sharpest) = (0.0_f32, 0.0_f32);
    for w in line.windows(3) {
        let (u, v) = (w[1].1 - w[0].1, w[2].1 - w[1].1);
        let turn = u.cross(v).length().atan2(u.dot(v)).to_degrees();
        turned += turn;
        sharpest = sharpest.max(turn);
    }
    let _ = writeln!(
        said,
        "  zip: {} vertices, {:.0} mm, {off:.1} mm off its chord, turns {turned:.0}° in all, {sharpest:.1}° at most in one step",
        line.len(),
        line[line.len() - 1].0 - line[0].0,
    );
}

/// The hem, around the vertical axis: only where it is one ring about the body.
fn hem_waves(rest: &Rest<'_>, said: &mut String) {
    let mut hem: Vec<(f32, f32, f32)> = rest
        .trim
        .iter()
        .zip(rest.pos)
        .filter(|(t, _)| t[0][HEM] > REACH_MM - 0.5)
        .map(|(_, p)| (p.z.atan2(p.x), p.x.hypot(p.z), p.y))
        .collect();
    hem.sort_by(|a, b| a.0.total_cmp(&b.0));
    if hem.len() < 9 {
        return;
    }
    // Peaks and troughs of the radius at least `WAVE_MM` apart, around the ring.
    let n = hem.len();
    let radius: Vec<f32> = (0..n)
        .map(|i| (hem[(i + n - 1) % n].1 + hem[i].1 + hem[(i + 1) % n].1) / 3.0)
        .collect();
    let (mut waves, mut depth) = (0_u32, 0.0_f32);
    let (mut low, mut high, mut rising) = (radius[0], radius[0], true);
    for &r in radius.iter().chain(radius.iter().take(n / 4)) {
        if rising {
            high = high.max(r);
            if r < high - WAVE_MM {
                waves += 1;
                depth += high - low;
                rising = false;
                low = r;
            }
        } else {
            low = low.min(r);
            if r > low + WAVE_MM {
                rising = true;
                high = r;
            }
        }
    }
    let (r_min, r_max) = radius
        .iter()
        .fold((f32::MAX, 0.0_f32), |(lo, hi), &r| (lo.min(r), hi.max(r)));
    let (y_min, y_max) = hem.iter().fold((f32::MAX, f32::MIN), |(lo, hi), h| {
        (lo.min(h.2), hi.max(h.2))
    });
    // The lap past the start counts a quarter of the ring twice.
    let _ = writeln!(
        said,
        "  hem: {n} vertices, {:.1} waves around, {:.0} mm deep on average, radius {r_min:.0}–{r_max:.0} mm, height {y_min:.0}–{y_max:.0} mm",
        waves as f32 / 1.25,
        if waves > 0 { depth / waves as f32 } else { 0.0 },
    );
}

/// What is said of one garment at rest.
fn measure(app: &App, pos: &[Vec3]) -> String {
    let scene = app.engine().scene();
    let garment = scene.drape.garment().expect("the garment worn");
    let rest = Rest {
        garment,
        trim: scene.drape.trim(),
        zips: scene.drape.zips(),
        pairs: scene.drape.sewing().pairs,
        pos,
    };
    let where_ = std::env::var("MOU_STIFF_WHERE").is_ok();
    let mut said = String::new();
    hinges(&rest, where_, &mut said);
    seams(&rest, where_, &mut said);
    zip_line(&rest, &mut said);
    hem_waves(&rest, &mut said);
    let between = garment
        .hinges
        .iter()
        .filter(|h| {
            let piece = |v: u32| garment.vertex_base.partition_point(|&b| b <= v);
            piece(h.v[2]) != piece(h.v[3])
        })
        .count();
    let _ = writeln!(said, "  hinges between two pieces: {between}");
    said
}

/// The garment seen from above, 1 px a mm, the front at the bottom: every vertex a grey dot,
/// the hem black, the seams blue, the zip red.
fn plan(app: &App, pos: &[Vec3]) -> Vec<u8> {
    let scene = app.engine().scene();
    let (trim, zips) = (scene.drape.trim(), scene.drape.zips());
    let (width, height) = (WIDTH as i32, HEIGHT as i32);
    let mut rgba = vec![255_u8; (WIDTH * HEIGHT * 4) as usize];
    let mut dot = |p: Vec3, half: i32, colour: [u8; 3]| {
        let (x, y) = (width / 2 + p.x as i32, height / 2 + p.z as i32);
        for (dx, dy) in (-half..=half).flat_map(|dy| (-half..=half).map(move |dx| (dx, dy))) {
            let (x, y) = (x + dx, y + dy);
            if (0..width).contains(&x) && (0..height).contains(&y) {
                let k = ((y * width + x) * 4) as usize;
                rgba[k..k + 3].copy_from_slice(&colour);
            }
        }
    };
    for &p in pos {
        dot(p, 0, [200, 200, 200]);
    }
    for (v, &p) in pos.iter().enumerate() {
        let [seam, hem, zip] = near(trim, zips, v as u32);
        if zip < 1.0 {
            dot(p, 2, [220, 30, 30]);
        } else if hem < 0.5 {
            dot(p, 2, [0, 0, 0]);
        } else if seam < 0.5 {
            dot(p, 1, [40, 90, 220]);
        }
    }
    rgba
}

fn crossed(garment: &Garment, pos: &[Vec3]) -> u32 {
    let at: Vec<[f32; 4]> = pos.iter().map(|p| p.extend(0.0).to_array()).collect();
    let mut weld = Vec::new();
    weld_classes(garment.vertex_count(), &garment.links, &mut weld);
    let mut work = CrossWork::new();
    crossings(&at, &garment.indices, &weld, &mut work).pairs
}

/// A garment, its document, and the views with their names.
type Views = (&'static str, &'static str, [(&'static str, Eye); 5]);

/// The garments and how each is looked at.
fn garments() -> [Views; 5] {
    // A point of the whole view brought to the middle, near so many times.
    let close =
        |view, zoom: f32, y: f32| Eye::near(view, zoom, [0.5, (y * zoom - 0.5) / (zoom - 1.0)]);
    let (back, front, left) = (ViewPreset::Back, ViewPreset::Front, ViewPreset::Left);
    // From below, to see the ring of the hem.
    let under = Eye {
        turn: [0.0, -330.0],
        ..Eye::near(front, 1.6, [0.5, 0.62])
    };
    let views = |y: f32| {
        [
            ("dietro", Eye::of(back)),
            ("dietro-vicino", close(back, 3.0, y)),
            ("fianco", Eye::of(left)),
            ("davanti", Eye::of(front)),
            ("sotto", under),
        ]
    };
    [
        ("abito", ABITO, views(0.42)),
        ("pantaloni", PANTALONI, views(0.48)),
        ("gonna-ruota", GONNA_RUOTA, views(0.55)),
        ("gonna-piega", GONNA_PIEGA, views(0.55)),
        ("corpetto-manica-lunga", MANICA_LUNGA, views(0.3)),
    ]
}

/// `json` at size 44 in `fabric`, worn in the product until it is still or given up.
fn worn(json: &str, fabric: FabricPreset) -> Option<(App, Clock, bool)> {
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, json, PhysicalSize::new(WIDTH, HEIGHT), 44);
    app.set_drape_speed(4.0);
    if fabric != FabricPreset::Tela {
        app.engine_mut().submit(Command::Edit {
            edit: Edit::SetFabric { fabric },
            gesture: Some(GestureId(1)),
        });
    }
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    for _ in 0..GIVE_UP {
        clock.frame(&mut app);
        match app.engine().drape_view().state {
            DrapeState::Still {} => return Some((app, clock, true)),
            DrapeState::Unavailable { reason } => panic!("{reason:?}"),
            _ => {}
        }
    }
    Some((app, clock, false))
}

/// The measures of the garments in the three fabrics, and their images if asked for.
#[test]
#[ignore = "a measure that prints: how the cloth folds along seams, hems and zips"]
fn the_folds_along_seams_hems_and_zips_are_printed() {
    let dir = std::env::var("MOU_STIFF_DUMP").ok();
    let only = std::env::var("MOU_ONLY").ok();
    for (what, json, eyes) in garments() {
        for fabric in [FabricPreset::Tela, FabricPreset::Seta, FabricPreset::Jeans] {
            let key = format!("{fabric:?}").to_lowercase();
            if only
                .as_ref()
                .is_some_and(|o| !format!("{what} {key}").contains(o.as_str()))
            {
                continue;
            }
            let Some((mut app, mut clock, still)) = worn(json, fabric) else {
                return;
            };
            let pos = positions(&app);
            let garment = app.engine().scene().drape.garment().expect("worn");
            println!(
                "{what} 44 {key}: still {still}, {:?} steps, given up {}, {} pairs cross, {} hinges",
                app.cloth_steps().1,
                app.cloth_given_up(),
                crossed(garment, &pos),
                garment.hinges.len(),
            );
            print!("{}", measure(&app, &pos));
            if let Some(dir) = &dir {
                write_bmp(&format!("{dir}/{what}-{key}-pianta.bmp"), &plan(&app, &pos));
                for (name, eye) in eyes {
                    let pixels = shot(&mut app, &mut clock, eye, BODY_GREY);
                    write_bmp(&format!("{dir}/{what}-{key}-{name}.bmp"), &pixels);
                }
            }
        }
    }
}
