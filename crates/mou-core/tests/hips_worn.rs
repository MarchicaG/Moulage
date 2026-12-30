//! The outline of the hips seen from the front: of the body of every size, and of the reference
//! trousers and jumpsuit worn on it.
//!
//! **Why.** At the size 54 the trousers and the jumpsuit showed a bump at each hip. Measured here
//! (2026-12-25, Tela, the product path of `common/drape_app.rs`), the bump was the body's. The
//! numbers of this list are those of the body before its flanks were filled:
//!
//! - *The cloth follows the body.* From the waist to the widest point the outline of the cloth
//!   is 0 to 10 mm outside the skin at the sizes 44, 50 and 54 alike, and never more than 2 mm
//!   outside the working surface the pattern was traced on. Under the widest point the leg falls
//!   straight (D164) while the thigh goes back in: 14 mm of air at the 44 and 25 at the 54,
//!   130 mm lower.
//! - *The pattern has no cloth to spare there.* The section of the worn trousers, measured on
//!   the paper, is within 20 mm of the girth of the working surface at every level from the
//!   waist to the line of the hips, at the three sizes (girths of 740 to 1260 mm).
//! - *The body grows as a pear.* The outline of the skin turns at the hips by 15° at the 44,
//!   23° at the 50 and 29° at the 54 (chords of 100 mm): 2° to 3° more at every size from the
//!   40 on. The cloth turns about half as much: 7°, 12° and 17°.
//! - *From the size 50 the thigh no longer follows.* `Weight` reaches its limit there (2,
//!   `WEIGHT_LIMITS` of `mou_mesh::body::fit`), and the hips grow by the local target alone: a
//!   band about 300 mm tall centred on the line of the hips, which pushes each side out by
//!   14 mm from the 50 to the 54. The girth of the thigh 80 mm under the crotch is 615, 630, 633
//!   and 636 mm at the sizes 48 to 54, and the side goes back in by 13, 17, 20 and 27 mm in the
//!   150 mm under the widest point (7 mm at the 44).
//!
//! A higher limit of `Weight` is not the remedy: at 2.5 and at 3 the thigh of the 54 grows (665
//! and 697 mm) but the fold of the flank under the waist deepens (a ruler from the waist to the
//! hip bridges 14 mm at 2, 17 at 2.5, 19 at 3), which is why the limit is 2.
//!
//! **The remedy** (2026-12-28) is in `mou_mesh::body::flank`: what the local target of the hips
//! leaves hollow above and below its band is filled, away from every measurement. The skin now
//! turns by 20°, 19° and 17° at the sizes 50, 52 and 54 (it was 23°, 26° and 29°), the ruler
//! bridges 8 mm at the 54, the thigh is 633, 642 and 652 mm, and the trousers of the 54 turn by
//! 12° instead of 17°. The sizes up to the 48 are the same to the bit.
//!
//! **What is checked.** That worn, at the size 54, the outline is the body's: no farther out
//! than the working surface by more than [`OUTSIDE_MM`], and turning at the hips no more than
//! the skin does. A bump that came from the pose, the contact or the pattern would fail it.
//!
//! **The tables** (`--ignored --nocapture`): `hips`, the worn garments level by level, with
//! pictures in `MOU_HIP_DUMP=<folder>` (`MOU_HIP_CASES`, default `pantaloni,tuta`;
//! `MOU_HIP_SIZES`, default `44,50,54`); `bodies`, the nine sizes; `axes`, what each local
//! target adds to the outline from the size 50 to the 54.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;

use drape_app::{Clock, GIVE_UP, app_sized, gpu_or_skip, positions};
use glam::{Vec2, Vec3, Vec3A};
use mou_core::{
    BodyScene, Command, DrapeState, Edit, Engine, FabricPreset, GestureId, Measurement, ViewPreset,
};
use mou_mesh::body::{MorphWeights, TargetAxis, apply_morph};
use mou_mesh::{FaceId, Topology};
use mou_render::PhysicalSize;
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, shot, write_bmp};

const PANTALONI: &str = include_str!("../../../tests/golden/pantaloni/project.json");
const TUTA: &str = include_str!("../../../tests/golden/tuta/project.json");
const GONNA_GUIDATA: &str = include_str!("../../../tests/golden/gonna-guidata/project.json");
const GONNA_VOLANT: &str = include_str!("../../../tests/golden/gonna-volant/project.json");
const GONNA_RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");
const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

/// Worn, the outline of the cloth is at most this far outside the working surface between the
/// waist and the widest point, mm. Measured: 0.1 (trousers, 54). A bump one sees is 10 and more.
const OUTSIDE_MM: f32 = 5.0;
/// The outline of the cloth may turn at the hips by this much more than the skin, degrees.
/// Measured: it turns 5° to 6° less.
const TURN_SLACK_DEG: f32 = 1.0;
/// Under the waist the outline is read from here, mm: the first rows of the cloth are the band.
const BELOW_WAIST_MM: f32 = 20.0;
/// The outline is read down to this far under the line of the hips, mm: above the crotch
/// of every size, so that the two legs are still one section.
const BELOW_HIPS_MM: f32 = 140.0;
/// The outline is read by chords of this length, mm, as `common/leg_shape.rs` reads the leg.
const CHORD_MM: f32 = 100.0;
/// The levels are this far apart, mm.
const STEP_MM: f32 = 10.0;
/// What is farther than this from the plane of symmetry is an arm, mm.
const ARMS_MM: f32 = 300.0;
/// The front of both thighs is within this of the middle, mm.
const THIGHS_MM: f32 = 120.0;

type Tri = [Vec3; 3];

fn triangles(topo: &Topology, pos: &[Vec3A]) -> Vec<Tri> {
    (0..topo.face_count())
        .map(|f| {
            topo.face_vertices(FaceId(f))
                .map(|v| Vec3::from(pos[v.0 as usize]))
        })
        .collect()
}

/// Where the plane at the height `y` cuts the triangle: two points, as shares along the edges
/// `k → k + 1` they are on.
fn cut(t: &Tri, y: f32) -> Option<[(usize, f32); 2]> {
    let mut ends = [(0, 0.0); 2];
    let mut found = 0;
    for k in 0..3 {
        let (a, b) = (t[k], t[(k + 1) % 3]);
        if (a.y > y) != (b.y > y) && found < 2 {
            ends[found] = (k, (y - a.y) / (b.y - a.y));
            found += 1;
        }
    }
    (found == 2).then_some(ends)
}

fn along(t: &Tri, (k, s): (usize, f32)) -> Vec3 {
    t[k] + (t[(k + 1) % 3] - t[k]) * s
}

/// The outline from the front at the height `y`: the largest x of the section, the arms left
/// out. The bodies and the garments here are symmetric: one side says both.
fn outline(tris: &[Tri], y: f32) -> f32 {
    let mut most = f32::NEG_INFINITY;
    for t in tris {
        for end in cut(t, y).into_iter().flatten() {
            let p = along(t, end);
            if p.x.abs() < ARMS_MM {
                most = most.max(p.x);
            }
        }
    }
    most
}

/// The length of the section at the height `y`, the arms left out. It follows the surface into
/// every hollow: longer than the taut tape of the measurements.
fn girth(tris: &[Tri], y: f32) -> f32 {
    let mut len = 0.0;
    for t in tris {
        if let Some([a, b]) = cut(t, y) {
            let (a, b) = (along(t, a), along(t, b));
            if a.x.abs().max(b.x.abs()) < ARMS_MM {
                len += a.distance(b);
            }
        }
    }
    len
}

/// The largest turn of the outline `at` between two chords of [`CHORD_MM`] that follow each
/// other, degrees, and the height of the corner: read from `high` down to `low`.
fn largest_turn(low: f32, high: f32, at: impl Fn(f32) -> f32) -> (f32, f32) {
    let lean = |over: f32, under: f32| ((under - over) / CHORD_MM).atan().to_degrees();
    let mut worst = (0.0_f32, high);
    let mut y = high - CHORD_MM;
    while y - CHORD_MM >= low {
        let turn = lean(at(y + CHORD_MM), at(y)) - lean(at(y), at(y - CHORD_MM));
        if turn > worst.0 {
            worst = (turn, y);
        }
        y -= STEP_MM;
    }
    worst
}

/// The height of the line of a measurement.
fn height(body: &BodyScene, key: Measurement) -> f32 {
    let line = body.measure_line(key);
    line.points.iter().map(|p| p.y).sum::<f32>() / line.points.len() as f32
}

/// The body of the size alone, fitted.
fn body_of(size: u32) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(9000),
    });
    engine.settle();
    engine
}

/// The garment worn at rest on the body of a size, with what the outline is read from.
struct Worn {
    waist: f32,
    hips: f32,
    skin: Vec<Tri>,
    /// The working surface: what the pattern was traced on.
    form: Vec<Tri>,
    cloth: Vec<Tri>,
    /// Per triangle of the cloth, its corners on the paper.
    paper: Vec<[Vec2; 3]>,
    steps: Option<u32>,
}

impl Worn {
    /// `None` without a GPU. With `dump`, pictures of the front and of the back go there.
    fn new(
        name: &str,
        json: &str,
        size: u32,
        fabric: FabricPreset,
        dump: Option<&str>,
    ) -> Option<Self> {
        let gpu = gpu_or_skip()?;
        let mut app = app_sized(gpu, json, PhysicalSize::new(WIDTH, HEIGHT), size);
        app.set_drape_speed(4.0);
        let engine = app.engine_mut();
        engine.submit(Command::Edit {
            edit: Edit::SetFabric { fabric },
            gesture: None,
        });
        if let Ok(mm) = std::env::var("MOU_HIP_EASE") {
            let mm = mm.parse().expect("millimetres");
            engine.submit(Command::Edit {
                edit: Edit::SetEase { mm },
                gesture: None,
            });
            engine.settle();
        }
        engine.submit(Command::SetWorn { on: true });
        engine.settle();
        let mut clock = Clock(0.0);
        let mut still = false;
        for _ in 0..GIVE_UP {
            clock.frame(&mut app);
            match app.engine().drape_view().state {
                DrapeState::Still {} => {
                    still = true;
                    break;
                }
                DrapeState::Unavailable { reason } => panic!("{name} {size}: {reason:?}"),
                _ => {}
            }
        }
        assert!(still, "{name} {size}: never comes to rest");
        let pos = positions(&app);
        let scene = app.engine().scene();
        let body = &scene.body;
        let garment = scene.drape.garment().expect("worn");
        let corners = |t: &[u32]| [t[0] as usize, t[1] as usize, t[2] as usize];
        let worn = Self {
            waist: height(body, Measurement::Waist),
            hips: height(body, Measurement::Hips),
            skin: triangles(body.topology(), body.skin_positions()),
            form: triangles(body.topology(), body.positions()),
            cloth: garment
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| corners(t).map(|v| pos[v]))
                .collect(),
            paper: garment
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| corners(t).map(|v| Vec2::from(garment.rest[v].uv)))
                .collect(),
            steps: app.cloth_steps().1,
        };
        if let Some(dir) = dump {
            for (view, tag) in [(ViewPreset::Front, "front"), (ViewPreset::Back, "back")] {
                let image = shot(
                    &mut app,
                    &mut clock,
                    Eye::near(view, 2.2, [0.5, 0.5]),
                    BODY_GREY,
                );
                write_bmp(&format!("{dir}/{name}-{size}-{tag}.bmp"), &image);
            }
        }
        Some(worn)
    }

    /// The section of the cloth at the height `y` measured on the paper: the cut of every
    /// triangle carried to its place at rest.
    fn paper_girth(&self, y: f32) -> f32 {
        let mut len = 0.0;
        for (t, rest) in self.cloth.iter().zip(&self.paper) {
            if let Some(ends) = cut(t, y) {
                let [a, b] = ends.map(|(k, s)| rest[k] + (rest[(k + 1) % 3] - rest[k]) * s);
                len += a.distance(b);
            }
        }
        len
    }

    /// From under the band to under the hips: the heights the outline is read between.
    fn span(&self) -> (f32, f32) {
        (self.hips - BELOW_HIPS_MM, self.waist - BELOW_WAIST_MM)
    }

    /// The height where the working surface is widest.
    fn widest(&self) -> f32 {
        let (low, high) = self.span();
        let mut best = (f32::NEG_INFINITY, high);
        let mut y = high;
        while y >= low {
            let x = outline(&self.form, y);
            if x > best.0 {
                best = (x, y);
            }
            y -= STEP_MM;
        }
        best.1
    }

    /// How far the outline of the cloth is outside the working surface at most between the band
    /// and the widest point, mm, and at which height.
    fn outside(&self) -> (f32, f32) {
        let (low, high) = (self.widest(), self.span().1);
        let mut worst = (f32::NEG_INFINITY, high);
        let mut y = high;
        while y >= low {
            let out = outline(&self.cloth, y) - outline(&self.form, y);
            if out > worst.0 {
                worst = (out, y);
            }
            y -= STEP_MM;
        }
        worst
    }

    /// The largest turn of the outline of `tris` between the band and under the hips.
    fn turn(&self, tris: &[Tri]) -> (f32, f32) {
        let (low, high) = self.span();
        largest_turn(low, high, |y| outline(tris, y))
    }
}

#[test]
fn at_the_largest_size_the_outline_of_the_hips_is_the_body_s() {
    for (name, json) in [("pantaloni", PANTALONI), ("tuta", TUTA)] {
        let Some(worn) = Worn::new(name, json, 54, FabricPreset::Tela, None) else {
            return;
        };
        let (out, at) = worn.outside();
        assert!(
            out <= OUTSIDE_MM,
            "{name} 54: the cloth is {out:.1} mm outside the working surface {:.0} mm above \
             the hips",
            at - worn.hips
        );
        let (cloth, at) = worn.turn(&worn.cloth);
        let (skin, _) = worn.turn(&worn.skin);
        assert!(
            cloth <= skin + TURN_SLACK_DEG,
            "{name} 54: the outline of the cloth turns by {cloth:.1}° {:.0} mm above the \
             hips, the skin by {skin:.1}°",
            at - worn.hips
        );
    }
}

fn sizes_asked() -> Vec<u32> {
    std::env::var("MOU_HIP_SIZES")
        .unwrap_or_else(|_| "44,50,54".to_owned())
        .split(',')
        .map(|s| s.trim().parse().expect("a size"))
        .collect()
}

#[test]
#[ignore = "a probe: prints a table per garment and size, 2 s each"]
fn hips() {
    let dump = std::env::var("MOU_HIP_DUMP").ok();
    let cases = std::env::var("MOU_HIP_CASES").unwrap_or_else(|_| "pantaloni,tuta".to_owned());
    for name in cases.split(',') {
        let json = match name.trim() {
            "pantaloni" => PANTALONI,
            "tuta" => TUTA,
            "gonna-guidata" => GONNA_GUIDATA,
            "gonna-volant" => GONNA_VOLANT,
            "gonna-ruota" => GONNA_RUOTA,
            "abito" => ABITO,
            other => panic!("no garment {other}"),
        };
        for size in sizes_asked() {
            let Some(worn) = Worn::new(name, json, size, FabricPreset::Tela, dump.as_deref())
            else {
                return;
            };
            print_worn(name, size, &worn);
        }
    }
}

fn print_worn(name: &str, size: u32, worn: &Worn) {
    let (out, out_at) = worn.outside();
    let (cloth, cloth_at) = worn.turn(&worn.cloth);
    let (form, _) = worn.turn(&worn.form);
    let (skin, skin_at) = worn.turn(&worn.skin);
    println!(
        "\n== {name} {size}: at rest in {:?} steps; outside the working surface by {out:.1} mm \
         at {:.0}; turn of the skin {skin:.1}° at {:.0}, of the working surface {form:.1}°, of \
         the cloth {cloth:.1}° at {:.0}",
        worn.steps,
        out_at - worn.hips,
        skin_at - worn.hips,
        cloth_at - worn.hips,
    );
    println!(
        "{:>6} | {:>6} {:>6} {:>6} | {:>6} {:>6} | {:>6} {:>6} {:>6} {:>6} | {:>6} {:>6}",
        "y-hips",
        "skin",
        "form",
        "cloth",
        "c-skin",
        "c-form",
        "g-skin",
        "g-form",
        "g-clo",
        "g-pap",
        "p-skin",
        "p-form"
    );
    let (low, high) = worn.span();
    let mut y = high;
    while y >= low {
        let (skin, form, cloth) = (
            outline(&worn.skin, y),
            outline(&worn.form, y),
            outline(&worn.cloth, y),
        );
        let (g_skin, g_form, g_cloth, g_paper) = (
            girth(&worn.skin, y),
            girth(&worn.form, y),
            girth(&worn.cloth, y),
            worn.paper_girth(y),
        );
        println!(
            "{:>6.0} | {skin:>6.1} {form:>6.1} {cloth:>6.1} | {:>6.1} {:>6.1} | {g_skin:>6.0} \
             {g_form:>6.0} {g_cloth:>6.0} {g_paper:>6.0} | {:>6.0} {:>6.0}",
            y - worn.hips,
            cloth - skin,
            cloth - form,
            g_paper - g_skin,
            g_paper - g_form,
        );
        y -= 2.0 * STEP_MM;
    }
}

/// The front of `tris` at the height `y` and `x` from the middle: the largest z there.
fn front(tris: &[Tri], x: f32, y: f32) -> f32 {
    let mut most = f32::NEG_INFINITY;
    for t in tris {
        if let Some([a, b]) = cut(t, y) {
            let (a, b) = (along(t, a), along(t, b));
            if (a.x > x) != (b.x > x) {
                most = most.max(a.z + (b.z - a.z) * (x - a.x) / (b.x - a.x));
            }
        }
    }
    most
}

/// How far a line of points `(along, out)` is at most behind a ruler laid on it from outside, and
/// where: the ruler on every two points with all that is between them behind it.
fn behind_a_ruler(line: &[(f32, f32)]) -> (f32, f32) {
    let mut worst = (0.0, 0.0);
    let on = |a: (f32, f32), b: (f32, f32), s: f32| a.1 + (b.1 - a.1) * (s - a.0) / (b.0 - a.0);
    for &(s, out) in line {
        // The upper hull at `s`: the highest chord over it.
        let mut hull = out;
        for &a in line.iter().filter(|a| a.0 < s) {
            for &b in line.iter().filter(|b| b.0 > s) {
                hull = hull.max(on(a, b, s));
            }
        }
        if hull - out > worst.0 {
            worst = (hull - out, s);
        }
    }
    worst
}

/// The hollows one sees in front: under the belly, down the middle from the waist to
/// [`BELOW_HIPS_MM`] under the hips, and beside the crotch, across the front of the legs. Of the
/// skin, of the working surface the pattern is traced on, and of the cloth on it: what the cloth has
/// more than the working surface is of the fall, the rest is of the body.
#[test]
#[ignore = "a probe: prints a line per garment, size and fabric, 2 s each"]
fn hollows() {
    let fabrics = [FabricPreset::Tela, FabricPreset::Seta, FabricPreset::Jersey];
    let belly = [
        ("gonna-guidata", GONNA_GUIDATA),
        ("gonna-volant", GONNA_VOLANT),
        ("gonna-ruota", GONNA_RUOTA),
        ("abito", ABITO),
        ("pantaloni", PANTALONI),
        ("tuta", TUTA),
    ];
    for (name, json) in belly {
        for size in sizes_asked() {
            for fabric in fabrics {
                let Some(worn) = Worn::new(name, json, size, fabric, None) else {
                    return;
                };
                let (low, high) = worn.span();
                let steps = |low: f32, high: f32| {
                    std::iter::successors(Some(low), move |y| Some(y + STEP_MM))
                        .take_while(move |y| *y <= high)
                };
                // The front at every height as far as `wide` from the middle: a cloth laid over two
                // thighs goes straight from one to the other.
                let front_of = |tris: &[Tri], y: f32, wide: f32| {
                    steps(0.0, wide)
                        .map(|x| front(tris, x + 0.5, y))
                        .fold(f32::NEG_INFINITY, f32::max)
                };
                let down = |tris: &[Tri], wide: f32| {
                    let line: Vec<_> = steps(low, high)
                        .map(|y| (y, front_of(tris, y, wide)))
                        .collect();
                    let line: Vec<_> = line.into_iter().filter(|p| p.1.is_finite()).collect();
                    let (mm, at) = behind_a_ruler(&line);
                    format!("{mm:4.1} at {:5.0}", at - worn.hips)
                };
                print!(
                    "HOLLOW {name:14} {size} {fabric:7?} belly: skin {} form {} thighs {} cloth {}",
                    down(&worn.skin, 0.0),
                    down(&worn.form, 0.0),
                    down(&worn.form, THIGHS_MM),
                    down(&worn.cloth, 0.0)
                );
                if ["pantaloni", "tuta"].contains(&name) {
                    // From the middle to the side of a leg, at every height over the crotch.
                    let across = |tris: &[Tri]| {
                        let mut worst = (0.0, 0.0, 0.0);
                        for y in steps(worn.hips - 80.0, worn.hips - 10.0) {
                            let line: Vec<_> = steps(-10.0, 130.0)
                                .map(|x| (x + 0.5, front(tris, x + 0.5, y)))
                                .filter(|p| p.1.is_finite())
                                .collect();
                            let (mm, x) = behind_a_ruler(&line);
                            if mm > worst.0 {
                                worst = (mm, x, y - worn.hips);
                            }
                        }
                        format!("{:4.1} at x {:4.0} y {:4.0}", worst.0, worst.1, worst.2)
                    };
                    print!(
                        " | crotch: skin {} form {} cloth {}",
                        across(&worn.skin),
                        across(&worn.form),
                        across(&worn.cloth)
                    );
                }
                println!();
            }
        }
    }
}

/// The half section of the skin at the height `y` on the side x > 0: its length and its least x.
fn half_section(tris: &[Tri], y: f32) -> (f32, f32) {
    let (mut len, mut least) = (0.0, f32::INFINITY);
    for t in tris {
        if let Some([a, b]) = cut(t, y) {
            let (a, b) = (along(t, a), along(t, b));
            if a.x.min(b.x) >= 0.0 && a.x.max(b.x) < ARMS_MM {
                len += a.distance(b);
                least = least.min(a.x.min(b.x));
            }
        }
    }
    (len, least)
}

#[test]
#[ignore = "a probe: prints a table of the nine sizes"]
fn bodies() {
    println!(
        "{:>4} | {:>6} {:>6} {:>6} | {:>6} {:>6} {:>5} | {:>6} {:>6} | {:>6} {:>5} | {:>6}",
        "size",
        "Weight",
        "Waist",
        "Hips",
        "x-wai",
        "x-max",
        "at",
        "-150",
        "hollow",
        "turn",
        "at",
        "thigh"
    );
    for size in [38_u32, 40, 42, 44, 46, 48, 50, 52, 54] {
        let engine = body_of(size);
        let body = &engine.scene().body;
        let (waist, hips) = (
            height(body, Measurement::Waist),
            height(body, Measurement::Hips),
        );
        let skin = triangles(body.topology(), body.skin_positions());
        // The outline every 2 mm from the waist to the widest point.
        let mut levels = vec![waist];
        while levels[levels.len() - 1] > hips - BELOW_HIPS_MM {
            levels.push(levels[levels.len() - 1] - 2.0);
        }
        let profile: Vec<f32> = levels.iter().map(|y| outline(&skin, *y)).collect();
        let widest = (0..profile.len())
            .max_by(|a, b| profile[*a].total_cmp(&profile[*b]))
            .expect("levels");
        // A ruler laid on the side from the waist to the widest point rests on the upper hull
        // of the outline: how deep the hollow under it is at most.
        let mut hollow = 0.0_f32;
        for k in 1..widest {
            for i in 0..k {
                for j in k + 1..=widest {
                    let share = (levels[i] - levels[k]) / (levels[i] - levels[j]);
                    let ruler = profile[i] + (profile[j] - profile[i]) * share;
                    hollow = hollow.max(ruler - profile[k]);
                }
            }
        }
        let (turn, turn_at) = largest_turn(hips - BELOW_HIPS_MM, waist - BELOW_WAIST_MM, |y| {
            outline(&skin, y)
        });
        // The crotch: the first level where the section of one leg no longer reaches the
        // plane of symmetry.
        let mut crotch = hips;
        while half_section(&skin, crotch).1 < 3.0 {
            crotch -= 2.0;
        }
        let w = body.weights();
        println!(
            "{size:>4} | {:>6.2} {:>6.2} {:>6.2} | {:>6.1} {:>6.1} {:>5.0} | {:>6.1} {hollow:>6.1} \
             | {turn:>6.1} {:>5.0} | {:>6.0}",
            w.get(TargetAxis::Weight),
            w.get(TargetAxis::WaistCirc),
            w.get(TargetAxis::HipsCirc),
            profile[0],
            profile[widest],
            levels[widest] - hips,
            outline(&skin, levels[widest] - 150.0) - profile[widest],
            turn_at - hips,
            half_section(&skin, crotch - 80.0).0,
        );
    }
}

#[test]
#[ignore = "a probe: prints what each local target adds to the outline from the 50 to the 54"]
fn axes() {
    let (small, large) = (body_of(50), body_of(54));
    let body = &large.scene().body;
    let hips = height(body, Measurement::Hips);
    let (asset, topo) = (body.asset(), body.topology());
    // The morph alone, without the references that follow it: the outline of the skin.
    let profile = |w: &MorphWeights| -> Vec<f32> {
        let mut pos = vec![Vec3A::ZERO; asset.neutral.len()];
        apply_morph(asset, w, &mut pos);
        let tris = triangles(topo, &pos);
        (0..18_u8)
            .map(|k| outline(&tris, hips + 200.0 - 20.0 * f32::from(k)))
            .collect()
    };
    let (w50, w54) = (small.scene().body.weights(), body.weights());
    // The size 54 with one weight put back to that of the 50.
    let without = |axis: TargetAxis| {
        let mut w = w54.clone();
        w.set(axis, w50.get(axis));
        profile(&w)
    };
    let (x54, x50) = (profile(w54), profile(w50));
    let (hip, waist, under) = (
        without(TargetAxis::HipsCirc),
        without(TargetAxis::WaistCirc),
        without(TargetAxis::UnderbustCirc),
    );
    println!(
        "{:>6} | {:>6} {:>6} | {:>6} {:>6} {:>6}",
        "y-hips", "x54", "x50", "Hips", "Waist", "Under"
    );
    for k in 0..x54.len() {
        println!(
            "{:>6.0} | {:>6.1} {:>6.1} | {:>6.1} {:>6.1} {:>6.1}",
            200.0 - 20.0 * k as f32,
            x54[k],
            x50[k],
            x54[k] - hip[k],
            x54[k] - waist[k],
            x54[k] - under[k],
        );
    }
}
