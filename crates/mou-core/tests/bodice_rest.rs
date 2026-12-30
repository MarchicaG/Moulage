//! Why `corpetto-piega` at size 54 did not come to rest (after M4-T19), on the reference
//! solver on the CPU with the field of the product: who is fast, where, since when, what
//! each pass does to them, and what a second pass of the skin changes. Probes that print; the
//! numbers are in `docs/plans/M4-note.md`, "Corpetto 54: perché non si ferma".
//!
//! ```text
//! cargo test -p mou-core --release --test bodice_rest -- --ignored --nocapture
//! ```
//!
//! The garment is the one the scene packs (15 mm, loops and weight, D83) and the step that
//! of the product (D86): [`DRAPE_SUBSTEPS`] substeps, seams once, Tela, soft compression
//! (D79), growth and ramp in [`DRAPE_GROW_S`]. The smallest case of the fault is a test of
//! `mou-sim` (`tests/cpu_crease.rs`).
#![cfg(not(target_arch = "wasm32"))]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use glam::{Vec3, Vec3A};
use mou_core::scene::drape::{DRAPE_GROW_S, DRAPE_SUBSTEPS};
use mou_core::{Command, Engine};
use mou_mesh::bvh::Bvh;
use mou_sim::cpu::{
    BAND_JUMP, COMPRESSION_SOFT, Cloth, Collider, Fabric, SKIN_PASSES, Settings, State, Uniforms,
    bands, bend, collide, links, predict, strain_colored, velocity,
};
use mou_sim::pack::Garment;
use mou_sim::sdf::SdfGrid;

const CORPETTO: &str = include_str!("../../../tests/golden/corpetto-piega/project.json");
const RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");

/// D81: at rest when no vertex is faster than this, mm/s, for [`REST_FRAMES`] frames in a
/// row after the growth.
const REST_SPEED_MM_S: f32 = 10.0;
const REST_FRAMES: u32 = 30;
/// The limit of D94c: 20 s after the growth.
const FRAMES: u32 = 1290;
/// The frames at the end over which the passes are measured.
const WATCH: u32 = 60;
/// The fastest vertices, listed.
const LISTED: usize = 12;

/// The passes that move a vertex, in the order of a substep.
const NAMES: [&str; 6] = ["predict", "strain", "bend", "links", "bands", "collide"];

fn settings(frame: u32) -> Settings {
    let s = (frame as f32 / 60.0 / DRAPE_GROW_S).min(1.0);
    Settings {
        substeps: DRAPE_SUBSTEPS,
        growth: s,
        ramp: s,
        compression: COMPRESSION_SOFT,
        ..Settings::default()
    }
}

/// What the passes did to a watched vertex over the watched frames.
#[derive(Default, Clone)]
struct Seen {
    /// Per pass: the sum over the substeps of the displacement of the pass along the
    /// direction of the net displacement of the substep, mm; and of its length.
    along: [f64; 6],
    size: [f64; 6],
    substeps: u32,
    /// The speed at the end of every watched frame, mm/s.
    speeds: Vec<f32>,
    /// Per watched substep: where the vertex ends, the displacement of every pass, and the
    /// field and its slope where the vertex is when the skin is first asked.
    moves: Vec<(Vec3, [Vec3; 6], f32, Vec3)>,
}

/// One substep with `skin_passes` passes of the skin (1 is the solver as it was,
/// [`SKIN_PASSES`] as it is), the displacement of every pass recorded for the vertices
/// `watch`; that of the skin is of its passes together.
fn substep_seen<C: Collider>(
    state: &mut State,
    cloth: &Cloth<'_>,
    u: &Uniforms,
    collider: &C,
    skin_passes: u32,
    watch: &[usize],
    seen: &mut [Seen],
) {
    let start: Vec<Vec3> = watch.iter().map(|&v| state.pos[v].truncate()).collect();
    let mut moved = vec![[Vec3::ZERO; 6]; watch.len()];
    let mut before = start.clone();
    let mut note = |state: &State, pass: usize| {
        for (k, &v) in watch.iter().enumerate() {
            let now = state.pos[v].truncate();
            moved[k][pass] = now - before[k];
            before[k] = now;
        }
    };
    predict(state, u);
    note(state, 0);
    strain_colored(state, cloth, u);
    note(state, 1);
    bend(state, cloth, u);
    note(state, 2);
    links(state, cloth, u);
    note(state, 3);
    bands(state, cloth, u);
    note(state, 4);
    let asked: Vec<(f32, Vec3)> = watch
        .iter()
        .map(|&v| collider.sample(state.pos[v].truncate()))
        .collect();
    for _ in 0..skin_passes {
        collide(state, collider, u);
    }
    note(state, 5);
    velocity(state, u);
    for (k, &v) in watch.iter().enumerate() {
        let end = state.pos[v].truncate();
        let dir = (end - start[k]).normalize_or_zero();
        for (pass, by) in moved[k].iter().enumerate() {
            seen[k].along[pass] += f64::from(by.dot(dir));
            seen[k].size[pass] += f64::from(by.length());
        }
        seen[k].substeps += 1;
        seen[k].moves.push((end, moved[k], asked[k].0, asked[k].1));
    }
}

/// The garment worn at a size, as the scene packs it, and the field of the skin.
struct Dressed {
    engine: Engine,
    garment: Garment,
    grid: SdfGrid,
}

fn dressed(size: u32) -> Dressed {
    dressed_in(CORPETTO, size)
}

fn dressed_in(json: &str, size: u32) -> Dressed {
    let mut engine = sim_garment::garment(json, size);
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
    let garment = engine
        .scene()
        .drape
        .garment()
        .expect("the garment worn")
        .clone();
    let grid = sim_garment::skin_field(&engine);
    Dressed {
        engine,
        garment,
        grid,
    }
}

/// What a vertex is in the garment: its piece, its triangles and area, its tape, its seams.
fn what(garment: &Garment, v: usize) -> String {
    let piece = garment
        .vertex_base
        .windows(2)
        .position(|w| (w[0] as usize..w[1] as usize).contains(&v));
    let band = garment.bands.iter().position(|b| {
        garment.band_vertices[b.first as usize..(b.first + b.count) as usize]
            .iter()
            .any(|e| (e & !BAND_JUMP) as usize == v)
    });
    let sewn: Vec<u32> = garment
        .links
        .iter()
        .filter(|l| l.a as usize == v || l.b as usize == v)
        .map(|l| if l.a as usize == v { l.b } else { l.a })
        .collect();
    let tris = garment.vert_tri_offsets[v + 1] - garment.vert_tri_offsets[v];
    format!(
        "piece {piece:?}, {tris} triangles, {:.1} mm², tape {band:?}, sewn to {sewn:?}",
        1.0 / garment.positions[v][3]
    )
}

/// Counts the frames towards D81.
#[derive(Default)]
struct Rest {
    quiet: u32,
    at: Option<u32>,
}

impl Rest {
    fn frame(&mut self, frame: u32, top: f32) {
        let still = frame as f32 / 60.0 >= DRAPE_GROW_S && top < REST_SPEED_MM_S;
        self.quiet = if still { self.quiet + 1 } else { 0 };
        if self.quiet == REST_FRAMES && self.at.is_none() {
            self.at = Some(frame);
        }
    }

    fn said(&self) -> String {
        self.at.map_or_else(
            || "never".to_owned(),
            |f| format!("at frame {f} ({:.2} s)", f as f32 / 60.0),
        )
    }
}

fn speeds(state: &State) -> impl Iterator<Item = f32> + '_ {
    state.vel.iter().map(|v| v.truncate().length())
}

/// A watched vertex at the end: where it is and what the field says there, what it is in
/// the garment, what each pass did to it over the watched frames, how far it is from where
/// it was posed; and with `detail` its last four substeps pass by pass.
fn listed(dressed: &Dressed, state: &State, vertex: usize, seen: &Seen, detail: bool) {
    let garment = &dressed.garment;
    let here = state.pos[vertex].truncate();
    let (field, slope) = dressed.grid.sample(here);
    let (low, high) = seen
        .speeds
        .iter()
        .fold((f32::MAX, 0.0_f32), |(lo, hi), x| (lo.min(*x), hi.max(*x)));
    eprintln!(
        "  vertex {vertex}: at ({:.2}, {:.2}, {:.2}), field {field:.3}, slope ({:+.2}, {:+.2}, \
         {:+.2}); {low:.1} to {high:.1} mm/s over the last {WATCH} frames; {}",
        here.x,
        here.y,
        here.z,
        slope.x,
        slope.y,
        slope.z,
        what(garment, vertex)
    );
    let seconds = f64::from(seen.substeps) / 60.0 / f64::from(DRAPE_SUBSTEPS);
    let shares: Vec<String> = NAMES
        .iter()
        .zip(seen.along.iter().zip(&seen.size))
        .map(|(name, (along, size))| {
            format!(
                "{name} {:+.1} (size {:.1})",
                along / seconds,
                size / seconds
            )
        })
        .collect();
    eprintln!("    along the way it moves, mm/s: {}", shares.join(", "));
    let [x, y, z, _] = garment.positions[vertex];
    let posed = Vec3::new(x, y, z);
    eprintln!(
        "    posed at ({x:.2}, {y:.2}, {z:.2}), field {:.3}: {:.2} mm from where it is",
        dressed.grid.sample(posed).0,
        posed.distance(here)
    );
    if !detail {
        return;
    }
    for (end, moved, field, slope) in &seen.moves[seen.moves.len() - 4..] {
        let said: Vec<String> = [0, 1, 5]
            .iter()
            .map(|&pass| {
                let by = moved[pass];
                format!("{} ({:+.3}, {:+.3}, {:+.3})", NAMES[pass], by.x, by.y, by.z)
            })
            .collect();
        let from = *end - here;
        eprintln!(
            "    {}; the skin first asked at field {field:.3}, slope ({:+.2}, {:+.2}, \
             {:+.2}); ends at ({:+.3}, {:+.3}, {:+.3}) from the last",
            said.join(", "),
            slope.x,
            slope.y,
            slope.z,
            from.x,
            from.y,
            from.z
        );
    }
}

/// The fall to the limit of D94c with `skin_passes` passes of the skin: the fastest vertex
/// by the frame, then for the fastest at the end what they are, where, and what each pass
/// did to them over the last [`WATCH`] frames ([`listed`]).
fn localise(size: u32, skin_passes: u32) {
    let dressed = dressed(size);
    let garment = &dressed.garment;
    let grid = &dressed.grid;
    let cloth = garment.cloth();
    cloth
        .check(garment.vertex_count(), &mut Vec::new())
        .expect("a cloth the solver takes");
    let mut state = garment.state();
    eprintln!(
        "corpetto-piega {size}, {skin_passes} passes of the skin: {} vertices, {} triangles, \
         {} links, {} tapes, pieces from {:?}",
        garment.vertex_count(),
        garment.triangle_count(),
        garment.links.len(),
        garment.bands.len(),
        garment.vertex_base,
    );
    let mut rest = Rest::default();
    let mut frame = 0;
    while frame < FRAMES - WATCH {
        frame += 1;
        let u = Uniforms::new(&Fabric::TELA, &settings(frame));
        for _ in 0..DRAPE_SUBSTEPS {
            substep_seen(&mut state, &cloth, &u, grid, skin_passes, &[], &mut []);
        }
        let (at, top) = speeds(&state)
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .expect("a vertex");
        rest.frame(frame, top);
        if frame <= 12 || frame.is_multiple_of(if frame < 120 { 6 } else { 120 }) {
            let fast = speeds(&state).filter(|s| *s > REST_SPEED_MM_S).count();
            eprintln!(
                "  frame {frame:4} ({:5.2} s): top {top:8.2} mm/s at vertex {at}, {fast} over \
                 {REST_SPEED_MM_S}",
                frame as f32 / 60.0
            );
        }
    }
    let mut order: Vec<usize> = (0..state.len()).collect();
    order.sort_by(|&a, &b| {
        let speed = |v: usize| state.vel[v].truncate().length();
        speed(b).total_cmp(&speed(a))
    });
    let watch: Vec<usize> = order.into_iter().take(LISTED).collect();
    let mut seen = vec![Seen::default(); watch.len()];
    while frame < FRAMES {
        frame += 1;
        let u = Uniforms::new(&Fabric::TELA, &settings(frame));
        for _ in 0..DRAPE_SUBSTEPS {
            substep_seen(&mut state, &cloth, &u, grid, skin_passes, &watch, &mut seen);
        }
        for (of, &vertex) in seen.iter_mut().zip(&watch) {
            of.speeds.push(state.vel[vertex].truncate().length());
        }
        rest.frame(frame, speeds(&state).fold(0.0, f32::max));
    }
    eprintln!(
        "  rest (D81): {}; at frame {frame}: top {:.1} mm/s, {} vertices over {REST_SPEED_MM_S}",
        rest.said(),
        speeds(&state).fold(0.0, f32::max),
        speeds(&state).filter(|s| *s > REST_SPEED_MM_S).count(),
    );
    for (k, (&vertex, of)) in watch.iter().zip(&seen).enumerate() {
        listed(&dressed, &state, vertex, of, k < 2);
    }
}

/// Where the armhole of the 54 ends: the lowest vertex of the left armhole at the limit,
/// with one pass of the skin (vertex 1400 of the garment).
const ARMPIT_54: Vec3 = Vec3::new(-189.0, 1162.1, -22.4);

/// The field of the product and the true skin on the three axes through `at`: the value,
/// the slope, the true distance and the point of the skin that is nearest.
fn profile(d: &Dressed, at: Vec3) {
    let body = &d.engine.scene().body;
    let bvh = Bvh::build(body.topology(), body.skin_positions());
    let truth = |p: Vec3| {
        bvh.closest_point(
            body.topology(),
            body.skin_positions(),
            Vec3A::from(p),
            60.0,
            |_| true,
        )
        .map_or((f32::NAN, Vec3A::NAN), |hit| (hit.dist, hit.position))
    };
    eprintln!(
        "  nodes from {:?}, {:?} of them",
        d.grid.origin(),
        d.grid.dims()
    );
    for (name, axis) in [("x", Vec3::X), ("y", Vec3::Y), ("z", Vec3::Z)] {
        eprintln!(
            "  along {name} through ({:.1}, {:.1}, {:.1}):",
            at.x, at.y, at.z
        );
        for k in -12..=12 {
            let off = k as f32 * 0.5;
            let p = at + axis * off;
            let (field, slope) = d.grid.sample_slope(p);
            let (dist, on) = truth(p);
            eprintln!(
                "    {off:+5.1}: field {field:6.3}, slope ({:+.2}, {:+.2}, {:+.2}); true skin \
                 {dist:5.2} mm away, at ({:.1}, {:.1}, {:.1})",
                slope.x, slope.y, slope.z, on.x, on.y, on.z
            );
        }
    }
}

/// The fall with `skin_passes` passes of the skin: when it rests, and the fastest vertex at
/// the end of every second.
fn fall(d: &Dressed, skin_passes: u32, frames: u32) -> String {
    let cloth = d.garment.cloth();
    let mut state = d.garment.state();
    let mut rest = Rest::default();
    let mut tops = Vec::new();
    for frame in 1..=frames {
        let u = Uniforms::new(&Fabric::TELA, &settings(frame));
        for _ in 0..DRAPE_SUBSTEPS {
            substep_seen(&mut state, &cloth, &u, &d.grid, skin_passes, &[], &mut []);
        }
        let top = speeds(&state).fold(0.0, f32::max);
        rest.frame(frame, top);
        if frame.is_multiple_of(60) {
            tops.push(format!("{top:.1}"));
        }
    }
    format!(
        "rest {}; {} over {REST_SPEED_MM_S} mm/s at the end; top by second: {}",
        rest.said(),
        speeds(&state).filter(|s| *s > REST_SPEED_MM_S).count(),
        tops.join(" ")
    )
}

/// Steps 1 and 3 of the diagnosis: the solver as it was (one pass of the skin).
#[test]
#[ignore = "a probe: prints, 6 s"]
fn the_bodice_at_54_with_one_pass_of_the_skin() {
    localise(54, 1);
}

/// The same fall with the solver as it is.
#[test]
#[ignore = "a probe: prints, 6 s"]
fn the_bodice_at_54_with_the_passes_of_the_solver() {
    localise(54, SKIN_PASSES);
}

/// The crease: what the field of the product and the true skin say round the vertex.
#[test]
#[ignore = "a probe: prints"]
fn the_armpit_of_the_54() {
    profile(&dressed(54), ARMPIT_54);
}

/// One push of a pass of the skin on a watched vertex (M4-T19b, step 0 of D96).
#[derive(Clone, Copy)]
struct Push {
    /// The depth under the thickness where the pass found the vertex, mm (> 0: it pushed).
    depth: f32,
    /// The direction of the push.
    normal: Vec3,
    /// The linear estimate of the depth where the vertex was at the start of the substep,
    /// `h + disp·n`, mm; and the depth read there, mm.
    start_estimate: f32,
    start_read: f32,
}

/// The two passes of the skin on vertex `v`, run here one by one as `cpu::collide` runs
/// them, and what each found.
fn passes_seen<C: Collider>(
    state: &mut State,
    collider: &C,
    u: &Uniforms,
    v: usize,
) -> [Option<Push>; 2] {
    let mut said = [None, None];
    for slot in &mut said {
        let p = state.pos[v].truncate();
        let disp = state.disp[v].truncate();
        let (distance, normal) = collider.sample(p);
        let depth = u.thickness - distance;
        if depth > 0.0 {
            *slot = Some(Push {
                depth,
                normal,
                start_estimate: depth + disp.dot(normal),
                start_read: u.thickness - collider.sample(p - disp).0,
            });
        }
        collide(state, collider, u);
    }
    said
}

/// Step 0 of M4-T19b: the bodice at `size` with the solver as it is, to the limit of D94c;
/// when it rests, and for the two fastest vertices at the end, substep by substep over the
/// last frames, which of the two passes of the skin push, `n₁·n₂`, the two depths and the
/// depth at the start of the substep (estimated and read). `at` is a frame at which to
/// also watch (the tail, before it stops).
fn wedge_probe(size: u32, at: u32) {
    let worn = dressed(size);
    let cloth = worn.garment.cloth();
    let mut state = worn.garment.state();
    let mut rest = Rest::default();
    let mut tops = Vec::new();
    for frame in 1..=FRAMES {
        let u = Uniforms::new(&Fabric::TELA, &settings(frame));
        let watching = frame == at;
        let watch: Vec<usize> = if watching {
            let mut order: Vec<usize> = (0..state.len()).collect();
            order.sort_by(|&a, &b| {
                let speed = |v: usize| state.vel[v].truncate().length();
                speed(b).total_cmp(&speed(a))
            });
            order.into_iter().take(2).collect()
        } else {
            Vec::new()
        };
        for sub in 0..DRAPE_SUBSTEPS {
            predict(&mut state, &u);
            strain_colored(&mut state, &cloth, &u);
            bend(&mut state, &cloth, &u);
            links(&mut state, &cloth, &u);
            bands(&mut state, &cloth, &u);
            if watch.is_empty() {
                for _ in 0..SKIN_PASSES {
                    collide(&mut state, &worn.grid, &u);
                }
            } else {
                // The passes are per vertex: watching one vertex runs them for all, twice,
                // and the others are the same as unwatched.
                for &v in &watch {
                    let mut copy = state.clone();
                    let seen = passes_seen(&mut copy, &worn.grid, &u, v);
                    let p = state.pos[v].truncate();
                    let said = |push: Option<Push>| {
                        push.map_or_else(
                            || "none".to_owned(),
                            |q| {
                                format!(
                                    "h {:.3} n ({:+.2}, {:+.2}, {:+.2}) start est {:+.3} \
                                     read {:+.3}",
                                    q.depth,
                                    q.normal.x,
                                    q.normal.y,
                                    q.normal.z,
                                    q.start_estimate,
                                    q.start_read
                                )
                            },
                        )
                    };
                    let dot = match seen {
                        [Some(a), Some(b)] => format!("{:+.3}", a.normal.dot(b.normal)),
                        _ => "-".to_owned(),
                    };
                    eprintln!(
                        "    v {v} sub {sub:2} at ({:.2}, {:.2}, {:.2}): 1: {} | 2: {} | \
                         n1.n2 {dot}",
                        p.x,
                        p.y,
                        p.z,
                        said(seen[0]),
                        said(seen[1])
                    );
                }
                for _ in 0..SKIN_PASSES {
                    collide(&mut state, &worn.grid, &u);
                }
            }
            velocity(&mut state, &u);
        }
        if watching {
            for &v in &watch {
                eprintln!(
                    "    v {v}: {:.1} mm/s at the end of frame {frame}",
                    state.vel[v].truncate().length()
                );
            }
        }
        let top = speeds(&state).fold(0.0, f32::max);
        rest.frame(frame, top);
        if frame.is_multiple_of(60) {
            tops.push(format!("{top:.1}"));
        }
        if rest.at.is_some() && frame > at {
            break;
        }
    }
    eprintln!(
        "corpetto-piega {size}: rest {}; top by second: {}",
        rest.said(),
        tops.join(" ")
    );
}

/// Step 0 of M4-T19b at 52 and 46 (`docs/plans/M4-note.md`, "Da T19b").
#[test]
#[ignore = "a probe: prints, a minute"]
fn the_wedge_at_52_and_46() {
    let at = std::env::var("WEDGE_AT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(300);
    let sizes: Vec<u32> = std::env::var("WEDGE_SIZES").map_or_else(
        |_| vec![52, 46],
        |s| s.split(',').filter_map(|x| x.parse().ok()).collect(),
    );
    for size in sizes {
        wedge_probe(size, at);
    }
}

/// The bodice and the wheel skirt at the three sizes with one, two and three passes of
/// the skin, sixteen seconds: past the rest of D81, to see what still stirs.
#[test]
#[ignore = "a probe: prints, a minute"]
fn the_three_sizes_by_the_passes_of_the_skin() {
    for (name, json) in [("corpetto-piega", CORPETTO), ("gonna-ruota", RUOTA)] {
        for size in [38, 44, 54] {
            let d = dressed_in(json, size);
            for passes in [1, 2, 3] {
                eprintln!(
                    "{name} {size}, {passes} passes of the skin: {}",
                    fall(&d, passes, 960)
                );
            }
        }
    }
}
