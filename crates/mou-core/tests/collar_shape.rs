//! The shape of a shirt collar and of a cuff on the garment as worn (M10, T8). `collar.wgsl` and
//! `band.wgsl` are run in a compute pass on the buffers they draw from, and what they say is held
//! against the true skin (the BVH of the body, never the field) and the triangles of the garment.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss)]

#[allow(dead_code)]
#[path = "common/collared.rs"]
mod collared;
#[allow(dead_code)]
#[path = "common/cuffed.rs"]
mod cuffed;
#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/drawn.rs"]
mod drawn;
#[path = "common/shape_pass.rs"]
mod shape_pass;

use cuffed::{LONG_GATHERED, SHIRT, Sleeved};
use drape_app::{Clock, Skin, app_sized, gpu_or_skip, positions};
use glam::Vec3;
use mou_core::scene::worn_collar::WornCollars;
use mou_core::{App, Command, EdgeKey, Edit, Mode};
use mou_mesh::bvh::Bvh;
use mou_render::{BandStyle, PhysicalSize};
use shape_pass::words;

const SIZES: [u32; 3] = [38, 46, 54];
/// Rows up the stand and down the fall that are looked at.
const ROWS: usize = 13;
/// The nearest to the skin the stand may be, mm.
const SKIN_LEAST_MM: f32 = 1.0;
/// Between the outer edge of the fall and the cloth it lies on, mm.
const CLOTH_MM: std::ops::RangeInclusive<f32> = 0.5..=3.0;
/// The least between that edge and the cloth as it is drawn, anywhere along it, mm.
const EDGE_LEAST_MM: f32 = 0.1;
/// How far past its seam the fall goes at the centre back at least, mm.
const PAST_SEAM_MM: f32 = 10.0;
/// Between a cuff and its sleeve, degrees.
const AXIS_DEG: f32 = 5.0;

const FOUND: &str = "@group(3) @binding(0) var<storage, read_write> found: array<vec4<f32>>;";

/// `collar.wgsl` as a module that needs no uniform of the renderer, with `body` in its entry.
fn collar_source(body: &str) -> String {
    let source = [
        include_str!("../../mou-render/src/shaders/cloth.wgsl"),
        include_str!("../../mou-render/src/shaders/skin.wgsl"),
        include_str!("../../mou-render/src/shaders/band.wgsl"),
        include_str!("../../mou-render/src/shaders/collar.wgsl"),
    ]
    .join("\n");
    let uniform = "return cloth.zip_tape.a;";
    assert!(source.contains(uniform), "where the thickness comes from");
    let source = source.replace(uniform, &format!("return {:?};", BandStyle::TELA.thick_mm));
    format!(
        "{source}\n{FOUND}
@compute @workgroup_size(64)
fn cs_shape(@builtin(global_invocation_id) id: vec3<u32>) {{
    if id.x >= arrayLength(&found) {{
        return;
    }}
    let head = collar_heads[0];
    let axis = collar_axis(head);
    let row = f32(id.x % {ROWS}u) / f32({ROWS}u - 1u);
    let line = id.x / {ROWS}u;
    {body}
}}"
    )
}

fn collar_buffers(worn: &WornCollars) -> Vec<Vec<u8>> {
    let columns = worn.columns.iter().flat_map(|c| {
        let floats = [c.at, c.along_mm, c.tall_mm, c.lift, c.cap].map(f32::to_bits);
        floats.into_iter().chain([c.head, c.last, 0])
    });
    let points = worn.points.iter().flat_map(|p| {
        let [a, b, c] = p.share.map(f32::to_bits);
        [p.at[0], p.at[1], p.at[2], 0, a, b, c, 0]
    });
    let guides = worn.guides.iter().flat_map(|g| {
        let floats = [g.ring, g.base, g.wide, g.deep_mm].into_iter();
        let floats = floats.chain(g.rest).chain(g.from_front_mm);
        floats.map(f32::to_bits).chain([g.way, 0])
    });
    let heads = worn.heads.iter().flat_map(|h| {
        let floats = [
            h.stand_mm,
            h.button_mm,
            h.hole_mm[0],
            h.hole_mm[1],
            h.len_mm,
            h.lap_mm,
        ];
        let all = h.ring.into_iter().chain(h.guides);
        all.chain(floats.map(f32::to_bits)).chain([0, 0])
    });
    vec![words(columns), words(points), words(guides), words(heads)]
}

/// Lines of [`ROWS`] points: `count` of them.
fn lines(app: &App, worn: &WornCollars, body: &str, count: usize) -> Vec<Vec<Vec3>> {
    let buffers = collar_buffers(worn);
    let all = shape_pass::run(app, &collar_source(body), true, &buffers, count * ROWS);
    let lines = all.chunks(ROWS);
    lines
        .map(|l| l.iter().map(|p| p.truncate()).collect())
        .collect()
}

fn skin(app: &App) -> Skin<'_> {
    let body = &app.engine().scene().body;
    Skin {
        topo: body.topology(),
        pos: body.skin_positions(),
        normals: body.skin_normals(),
        bvh: Bvh::build(body.topology(), body.skin_positions()),
    }
}

/// The triangles of the garment where the solver has them.
fn triangles(app: &App) -> Vec<[Vec3; 3]> {
    let at = positions(app);
    let garment = app.engine().scene().drape.garment().expect("a garment");
    let all = garment.indices.as_chunks::<3>().0.iter();
    all.map(|t| t.map(|v| at[v as usize])).collect()
}

/// The point of a triangle nearest to `p` (Ericson, Real-Time Collision Detection, 5.1.5).
fn nearest(p: Vec3, [a, b, c]: [Vec3; 3]) -> Vec3 {
    let on = |u: Vec3, v: Vec3| {
        let way = v - u;
        u + way * ((p - u).dot(way) / way.length_squared().max(1e-12)).clamp(0.0, 1.0)
    };
    let out = (b - a).cross(c - a);
    let inside = |u: Vec3, v: Vec3| (v - u).cross(p - u).dot(out) >= 0.0;
    if inside(a, b) && inside(b, c) && inside(c, a) {
        return p - out * ((p - a).dot(out) / out.length_squared().max(1e-12));
    }
    let sides = [on(a, b), on(b, c), on(c, a)];
    let near = |q: &Vec3| q.distance_squared(p);
    sides
        .into_iter()
        .min_by(|q, r| near(q).total_cmp(&near(r)))
        .expect("three")
}

fn from_cloth(p: Vec3, cloth: &[[Vec3; 3]]) -> f32 {
    let far = |t: &[Vec3; 3]| nearest(p, *t).distance(p);
    cloth.iter().map(far).fold(f32::MAX, f32::min)
}

/// `json` at `size` after `before`, worn and at rest.
fn worn(json: &str, size: u32, before: impl FnOnce(&mut App)) -> Option<(App, Clock)> {
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, json, PhysicalSize::new(128, 128), size);
    app.set_drape_speed(4.0);
    let mode = Mode::Pattern;
    app.engine_mut().submit(Command::SetMode { mode });
    cuffed::settle(app.engine_mut());
    before(&mut app);
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    clock.frame(&mut app);
    clock.until_still(&mut app);
    Some((app, clock))
}

fn golden(name: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    std::fs::read_to_string(root.join(name).join("project.json")).expect("a golden garment")
}

/// The entry that writes the under side of the way down, from the turn to the outer edge: `parts` lines
/// from a guide to the next.
fn under_side(parts: u32) -> String {
    format!(
        "let l = f32(line) / f32({parts}u);
            let f = fall_at(head, l, axis);
            let s = 1.0 + row;
            let ends = clamp(vec2<f32>(s - 0.02, s + 0.02), vec2<f32>(1.0), vec2<f32>(2.0));
            let down = fall_point(f, ends.y) - fall_point(f, ends.x);
            let aside = select(0.05, -0.05, line > 0u);
            let beside = fall_at(head, l + aside, axis);
            let right = (fall_point(beside, s) - fall_point(f, s)) * sign(aside);
            let n = unit_or(cross(down, right), f.out);
            found[id.x] = vec4<f32>(fall_point(f, s) - n * thickness(), 1.0);"
    )
}

/// Between the guides too the outer edge of the fall is over the garment, as that is drawn: behind the
/// shoulders, where the garment goes round between one guide and the next, it was up to 0.6 mm in it.
#[test]
fn the_edge_of_the_fall_is_over_the_drawn_cloth() {
    const PARTS: u32 = 4;
    let mut failures = Vec::new();
    for name in ["camicetta", "abito-chemisier", "abito-lungo"] {
        for size in [38, 44, 54] {
            let Some((app, _)) = worn(&golden(name), size, |app| {
                collared::put(app.engine_mut());
            }) else {
                return;
            };
            let collar = app.engine().scene().drape.collars();
            let count = (collar.heads[0].guides[1] - 1) * PARTS + 1;
            let fall = lines(&app, collar, &under_side(PARTS), count as usize);
            let points = drawn::drawn(&app, &drawn::source());
            let cloth: Vec<[drawn::Drawn; 3]> = points
                .as_chunks::<{ drawn::POINTS }>()
                .0
                .iter()
                .flat_map(|p| drawn::FLAT.map(|flat| flat.map(|k| p[k])))
                .collect();
            let over = |p: Vec3| {
                let to = |t: &[drawn::Drawn; 3]| p - nearest(p, t.map(|c| c.at));
                let near = |t: &[drawn::Drawn; 3]| to(t).length_squared();
                let t = cloth.iter().min_by(|a, b| near(a).total_cmp(&near(b)));
                let t = t.expect("a garment");
                let out: Vec3 = t.iter().map(|c| c.normal).sum();
                to(t).length().copysign(to(t).dot(out))
            };
            let mut edge: Vec<f32> = fall.iter().map(|l| over(l[ROWS - 1])).collect();
            edge.sort_by(f32::total_cmp);
            let [least, middle, most] = [0, edge.len() / 2, edge.len() - 1].map(|i| edge[i]);
            println!(
                "{name} {size}: the edge {least:.2} mm over the cloth at the least, {middle:.2} at the middle, {most:.2} at the most"
            );
            if least < EDGE_LEAST_MM || most > *CLOTH_MM.end() {
                failures.push(format!("{name} {size}: {least:.2} to {most:.2} mm"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The stand is clear of the neck and leans in, or up; the fall lies on the garment and hides the
/// seam of the neck.
#[test]
fn the_collar_stands_clear_and_lies_on_the_cloth() {
    let mut failures = Vec::new();
    for size in SIZES {
        let Some((app, _)) = worn(&golden("camicetta"), size, |app| {
            collared::put(app.engine_mut());
        }) else {
            return;
        };
        let collar = app.engine().scene().drape.collars();
        let head = collar.heads[0];
        let ring = head.ring[1] as usize;
        let stand = "let rib = rib_at(head, f32(line), axis);
            found[id.x] = vec4<f32>(rib.foot + rib.up * head.stand * row, 1.0);";
        let stand = lines(&app, collar, stand, ring);
        let guides = head.guides[1] as usize;
        let fall = lines(&app, collar, &under_side(1), guides);

        let skin = skin(&app);
        // The border itself is of the garment, which has its own test.
        let high = stand.iter().flat_map(|rib| &rib[ROWS / 3..]);
        let least = high
            .filter_map(|&p| skin.signed(p))
            .fold(f32::MAX, f32::min);
        let round = |row: usize| -> f32 {
            let at = |i: usize| stand[i % ring][row];
            (0..ring).map(|i| at(i).distance(at(i + 1))).sum()
        };
        let (foot, top) = (round(0), round(ROWS - 1));
        let cloth = triangles(&app);
        let off = |p: &Vec3| from_cloth(*p, &cloth);
        let edge: Vec<f32> = fall.iter().map(|l| off(&l[ROWS - 1])).collect();
        let nearest = fall.iter().flatten().map(off).fold(f32::MAX, f32::min);
        let edge = edge
            .iter()
            .fold((f32::MAX, 0.0_f32), |m, &d| (m.0.min(d), m.1.max(d)));
        // Along the cloth from the seam: the chord, no longer than that.
        let back = &fall[guides / 2];
        let foot_at = collar.guides[guides / 2].ring;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let seam = stand[(foot_at.round() as usize) % ring][0];
        let past = back[ROWS - 1].distance(seam);
        let below = seam.y - back[ROWS - 1].y;
        println!(
            "{size}: stand {least:.2} mm from the skin, {foot:.0} mm round at the foot, {top:.0} at the top; fall {nearest:.2} mm from the cloth at the least, {:.2}..{:.2} at its edge, {past:.1} mm past the seam behind, {below:.1} below it",
            edge.0, edge.1
        );
        let mut hold = |ok: bool, what: &str| {
            if !ok {
                failures.push(format!("{size}: {what}"));
            }
        };
        hold(least >= SKIN_LEAST_MM, "the stand is on the skin");
        hold(top <= foot, "the stand opens upwards");
        hold(nearest >= *CLOTH_MM.start(), "the fall is in the cloth");
        hold(CLOTH_MM.contains(&edge.1), "its edge is off the cloth");
        hold(
            past >= PAST_SEAM_MM && below > 0.0,
            "the seam is seen behind",
        );
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The way square to the plane nearest to `points`: the least of the axes of their second moments, by
/// power iteration on what is left of the trace.
fn square_to(points: &[Vec3]) -> Vec3 {
    let mean = points.iter().sum::<Vec3>() / points.len() as f32;
    let off = || points.iter().map(|&p| p - mean);
    let trace: f32 = off().map(Vec3::length_squared).sum();
    (0..200).fold(Vec3::new(0.3, 0.8, 0.5), |v, _| {
        let moved: Vec3 = off().map(|p| p * p.dot(v)).sum();
        (v * trace - moved).normalize()
    })
}

/// A cuff goes on from its sleeve along the axis of that, on both sides of the body, as long round at
/// its end as at its seam: it is a tube, however the arm is held.
#[test]
fn a_cuff_goes_on_along_its_sleeve() {
    let mut failures = Vec::new();
    for garment in [SHIRT, LONG_GATHERED] {
        for size in SIZES {
            let Some((app, _)) = cuffed_app(garment, size, 60.0) else {
                return;
            };
            let bands = app.engine().scene().drape.bands();
            assert_eq!(bands.heads.len(), 2, "one a sleeve");
            for (k, head) in bands.heads.iter().enumerate() {
                let ring = head.ring as usize;
                let source = format!(
                    "{}\n{}\n{}\n{FOUND}
@compute @workgroup_size(64)
fn cs_shape(@builtin(global_invocation_id) id: vec3<u32>) {{
    if id.x >= arrayLength(&found) {{
        return;
    }}
    let head = heads[{k}];
    let h = head.height * f32(id.x % {ROWS}u) / f32({ROWS}u - 1u);
    found[id.x] = vec4<f32>(cuff_at(head, f32(id.x / {ROWS}u), h).at, 1.0);
}}",
                    include_str!("../../mou-render/src/shaders/cloth.wgsl"),
                    include_str!("../../mou-render/src/shaders/skin.wgsl"),
                    include_str!("../../mou-render/src/shaders/band.wgsl"),
                );
                let columns = bands.columns.iter().flat_map(|c| {
                    let floats = [c.share, c.along, c.lift, c.cap, c.joint, c.ring];
                    c.at.into_iter().chain(floats.map(f32::to_bits))
                });
                let heads = bands.heads.iter().flat_map(|h| {
                    let floats = [h.height_mm, h.up, h.button, h.open].map(f32::to_bits);
                    h.columns.into_iter().chain([h.first, h.ring]).chain(floats)
                });
                let buffers = [words(columns), words(heads)];
                let found = shape_pass::run(&app, &source, false, &buffers, ring * ROWS);
                let rib = |i: usize| &found[(i % ring) * ROWS..][..ROWS];
                let round = |row: usize| -> f32 {
                    let at = |i: usize| rib(i)[row].truncate();
                    (0..ring).map(|i| at(i).distance(at(i + 1))).sum()
                };
                let middle = |row: usize| -> Vec3 {
                    let at = |i: usize| rib(i)[row].truncate();
                    let sides = (0..ring).map(|i| (at(i), at(i + 1)));
                    let sum = sides
                        .map(|(a, b)| 0.5 * (a + b) * a.distance(b))
                        .sum::<Vec3>();
                    sum / round(row)
                };
                let (foot, end) = (middle(0), middle(ROWS - 1));
                let way = (end - foot).normalize();
                let border: Vec<Vec3> = (0..ring).map(|i| rib(i)[0].truncate()).collect();
                let axis = square_to(&border);
                let off = way.angle_between(axis).to_degrees();
                let off = off.min(180.0 - off);
                let (foot_mm, end_mm) = (round(0), round(ROWS - 1));
                println!(
                    "{} {size}, {k}: {off:.1} degrees from its sleeve, {foot_mm:.0} mm round at the seam, {end_mm:.0} at the end",
                    garment.name
                );
                // It gives where the hand is; it does not where only the arm is.
                let most = if garment.gathered { 1.15 } else { 1.05 };
                if !(0.99..most).contains(&(end_mm / foot_mm)) {
                    failures.push(format!(
                        "{} {size}, {k}: {end_mm:.0} mm at the end",
                        garment.name
                    ));
                }
                if off > AXIS_DEG {
                    failures.push(format!(
                        "{} {size}, {k}: {off:.1} degrees off",
                        garment.name
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// `garment` with cuffs `mm` high, worn.
fn cuffed_app(garment: Sleeved, size: u32, mm: f64) -> Option<(App, Clock)> {
    worn(&golden(garment.name), size, |app| {
        let engine = app.engine_mut();
        if garment.gathered {
            for piece in cuffed::sleeves(engine, garment.end) {
                let (curve, on) = (garment.end, true);
                let edge = EdgeKey { piece, curve };
                cuffed::edit(engine, Edit::SetEdgeGathered { edge, on });
            }
        }
        cuffed::cuff(engine, garment.end, Some(mm));
    })
}
