//! The waves of the flounce on the hem of `gonna-volant`, at rest: the two sides of the body have
//! the same ones, and how many there are and how even is measured
//! (`docs/plans/volant-onde-note.md`).
//!
//! **Held**: the three cases that fell worst before the two halves of the garment were kept the
//! image of each other (`mou_sim::mirror`) rest with every vertex within [`TWIN_MM`] of the image of
//! its twin, and the waves of the flounce are the same on both sides.
//!
//! **Measured** (ignored): the outer edge of the flounce is followed all round. At each of its
//! vertices the **wave** is how far it stands out of the hem it hangs from, seen from above: along
//! the way out of the ring of the hem there, mm. A **crest** is a place where that is larger than in
//! the troughs on both its sides by [`CREST_MM`]. A line per case says the crests, where they are in
//! hundredths of the turn from the centre front, how far out, and how far the worst vertex of the
//! garment is from the image of its twin.
//!
//! ```text
//! MOU_WAVES_OUT=<folder> cargo test -p mou-core --release --test flounce_waves -- --ignored --nocapture
//! ```
//!
//! `MOU_SIZE=38,54` some sizes, `MOU_FABRIC=tela,seta` some fabrics. With `MOU_WAVES_OUT` each case
//! is photographed near the hem from the front, the left, the back and from under, and drawn from
//! above (`-plan`): the body cut at that height, the hem in grey, the outer edge in black and its
//! mirror image in red, which shows where the two sides differ. `MOU_WAVES_BARE=1` takes the flounce
//! off first and draws the hem of the skirt alone.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
// The drawing from above counts pixels: what is cast is checked to be inside the image.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;
#[allow(dead_code)]
#[path = "common/worn_rest.rs"]
mod worn_rest;

use std::collections::HashMap;

use drape_app::{Clock, GIVE_UP, app_sized, gpu_or_skip, positions};
use glam::{Vec2, Vec3};
use mou_core::{App, Command, CurveId, DrapeState, Edit, FabricPreset, GestureId, ViewPreset};
use mou_render::PhysicalSize;
use mou_sim::cpu::Collider;
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, shot, write_bmp};

const VOLANT: &str = include_str!("../../../tests/golden/gonna-volant/project.json");
const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

/// How far a vertex may rest from the image of its twin, mm. The pass of the mirror leaves them the
/// image of each other to the bit; what is read is the cloth as drawn, 0.0 to 0.1 mm at the 45
/// cases. Without the pass: 187 mm in denim at 44, 56 in silk at 40, 39 in wool at 54.
const TWIN_MM: f32 = 0.5;

/// The three that fell worst, one per kind of cloth that did: stiff, soft, thick.
const HELD: [(u32, FabricPreset); 3] = [
    (44, FabricPreset::Jeans),
    (40, FabricPreset::Seta),
    (54, FabricPreset::Lana),
];

/// What `wheel_twins` and the notes call even: the worst vertex this near the image of its twin, mm.
const EVEN_MM: f32 = 5.0;

/// The scale of the drawing from above.
const PX_PER_MM: f32 = 1.4;

/// A crest stands this far out of the troughs on both its sides, mm: a tenth of the depth of the
/// flounce of the reference skirt, what the eye reads as a wave and not as a ripple.
const CREST_MM: f32 = 5.0;

/// The outer edge of a flounce all round, and what it hangs from.
struct Rim {
    /// The vertices of the outer edge, from the centre front round by the side of `+x`.
    outer: Vec<u32>,
    /// Per vertex of the outer edge, the vertex of the inner edge nearest to it on the paper.
    hem: Vec<u32>,
}

impl Rim {
    fn of(app: &App) -> Self {
        let drape = &app.engine().scene().drape;
        let garment = drape.garment().expect("worn");
        let (flounce, first) = drape.flounce().expect("a flounce");
        let depth = flounce.rings().depth_mm as f32;
        let piece = |v: u32| garment.vertex_base.partition_point(|&b| b <= v) - 1;
        let uv = |v: u32| Vec2::from_array(garment.rest[v as usize].uv);
        let count = garment.vertex_count() as u32;
        // The inner edge: what is sewn to the garment.
        let sewn = garment.links.iter().filter(|l| l.rest1 == 0.0);
        let mut inner: Vec<u32> = sewn
            .clone()
            .filter(|l| l.a.min(l.b) < first && l.a.max(l.b) >= first)
            .map(|l| l.a.max(l.b))
            .collect();
        inner.sort_unstable();
        inner.dedup();
        let nearest = |v: u32| {
            let own = inner.iter().filter(|&&w| piece(w) == piece(v));
            own.map(|&w| (uv(v).distance(uv(w)), w))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .expect("an inner edge")
        };
        let far: HashMap<u32, u32> = (first..count)
            .map(|v| (v, nearest(v)))
            .filter(|(_, (mm, _))| *mm > depth - 1.0)
            .map(|(v, (_, w))| (v, w))
            .collect();
        // Its sides: those of one triangle alone between two of its vertices, and the joints of
        // the rings.
        let mut sides: HashMap<[u32; 2], u32> = HashMap::new();
        let (triangles, _) = garment.indices.as_chunks::<3>();
        for t in triangles {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if far.contains_key(&a) && far.contains_key(&b) {
                    *sides.entry([a.min(b), a.max(b)]).or_default() += 1;
                }
            }
        }
        let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
        let joints = sewn
            .filter(|l| far.contains_key(&l.a) && far.contains_key(&l.b))
            .map(|l| [l.a, l.b]);
        let alone = sides.iter().filter(|(_, n)| **n == 1).map(|(s, _)| *s);
        for [a, b] in alone.chain(joints) {
            next.entry(a).or_default().push(b);
            next.entry(b).or_default().push(a);
        }
        let at = |v: u32| Vec3::from_slice(&garment.positions[v as usize][..3]);
        let start = far
            .keys()
            .copied()
            .filter(|&v| at(v).z > 0.0)
            .min_by(|&a, &b| at(a).x.abs().total_cmp(&at(b).x.abs()))
            .expect("a front");
        let mut outer = vec![start];
        let mut last = start;
        // Towards `+x` first.
        let mut now = *next[&start]
            .iter()
            .max_by(|&&a, &&b| at(a).x.total_cmp(&at(b).x))
            .expect("a ring");
        while now != start {
            outer.push(now);
            let on = next[&now].iter().copied().find(|&v| v != last);
            (last, now) = (now, on.expect("a closed edge"));
            assert!(outer.len() <= far.len(), "the outer edge is not one ring");
        }
        // The two vertices of a joint are one place.
        outer.dedup_by(|a, b| at(*a).distance(at(*b)) < 1e-3);
        let hem = outer.iter().map(|v| far[v]).collect();
        Self { outer, hem }
    }

    /// Per vertex of the outer edge, how far it stands out of the hem seen from above, mm.
    fn waves(&self, pos: &[Vec3]) -> Vec<f32> {
        let n = self.outer.len();
        let flat = |v: u32| Vec2::new(pos[v as usize].x, pos[v as usize].z);
        let middle = self.hem.iter().map(|&v| flat(v)).sum::<Vec2>() / n as f32;
        (0..n)
            .map(|k| {
                // The way the hem runs, over a few of its vertices: the same vertex of the hem
                // serves more than one of the edge.
                let along = flat(self.hem[(k + 3) % n]) - flat(self.hem[(k + n - 3) % n]);
                let out = along.perp().normalize_or_zero();
                let here = flat(self.hem[k]);
                let out = if out.dot(here - middle) < 0.0 {
                    -out
                } else {
                    out
                };
                (flat(self.outer[k]) - here).dot(out)
            })
            .collect()
    }
}

/// The crests of `waves`, a closed ring: the places of the maxima that stand [`CREST_MM`] out of the
/// lowest place between each and the next, on both sides.
fn crests(waves: &[f32]) -> Vec<usize> {
    let n = waves.len();
    let lowest = (0..n)
        .min_by(|&a, &b| waves[a].total_cmp(&waves[b]))
        .expect("a ring");
    // From the lowest place of all, which is in no crest: a crest is kept when the edge has come
    // down from it by enough, and a trough when it has risen by enough.
    let mut found = Vec::new();
    let (mut top, mut bottom, mut rising) = (lowest, lowest, true);
    for step in 1..=n {
        let k = (lowest + step) % n;
        if rising {
            if waves[k] > waves[top] {
                top = k;
            } else if waves[top] - waves[k] > CREST_MM && waves[top] - waves[bottom] > CREST_MM {
                found.push(top);
                (bottom, rising) = (k, false);
            }
        } else if waves[k] < waves[bottom] {
            bottom = k;
        } else if waves[k] - waves[bottom] > CREST_MM {
            (top, rising) = (k, true);
        }
    }
    found.sort_unstable();
    found
}

/// What a case measures.
struct Measured {
    /// The crests: their place in hundredths of the turn and how far out, mm.
    crests: Vec<(u32, f32)>,
    /// The widest and the narrowest gap between two crests next to each other, as shares of the
    /// mean one.
    gaps: [f32; 2],
    /// How far the worst vertex is from the image of its twin, mm.
    apart: f32,
    /// How much the wave at a vertex of the edge differs from the one at its twin, mm, at worst.
    /// A wave is measured from the vertex of the hem nearest on the paper, which at a tie is not
    /// the twin of the one the other side took: half a millimetre at 44 with nothing apart.
    waves_apart: f32,
    steps: u32,
    still: bool,
}

/// Per vertex, the one that starts nearest to its mirror image.
fn twins(start: &[[f32; 4]]) -> Vec<usize> {
    let at = |p: &[f32; 4]| Vec3::from_slice(&p[..3]);
    let twin = |p: &[f32; 4]| {
        let image = at(p) * Vec3::new(-1.0, 1.0, 1.0);
        let far = (0..).zip(start).map(|(v, q)| (at(q).distance(image), v));
        let (_, v): (f32, usize) = far.min_by(|a, b| a.0.total_cmp(&b.0)).expect("a vertex");
        v
    };
    start.iter().map(twin).collect()
}

fn worn(size: u32, fabric: FabricPreset) -> Option<(App, Clock, bool)> {
    let mut app = app_sized(
        gpu_or_skip()?,
        VOLANT,
        PhysicalSize::new(WIDTH, HEIGHT),
        size,
    );
    app.set_drape_speed(4.0);
    app.engine_mut().submit(Command::Edit {
        edit: Edit::SetFabric { fabric },
        gesture: None,
    });
    if std::env::var("MOU_WAVES_BARE").is_ok() {
        let gesture = GestureId(701);
        app.engine_mut().submit(Command::SetFlounce {
            curve: CurveId(1),
            flounce: None,
            gesture,
        });
        app.engine_mut().submit(Command::EndGesture { gesture });
    }
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    let mut still = false;
    for _ in 0..GIVE_UP {
        clock.frame(&mut app);
        if app.engine().drape_view().state == (DrapeState::Still {}) {
            still = true;
            break;
        }
    }
    Some((app, clock, still))
}

fn measure(app: &App, still: bool) -> (Measured, Rim, Vec<Vec3>) {
    let pos = positions(app);
    let rim = Rim::of(app);
    let waves = rim.waves(&pos);
    let n = waves.len();
    let found = crests(&waves);
    let place = |k: usize| (100 * k / n) as u32;
    let mut gaps = [0.0, f32::MAX];
    for (k, &crest) in found.iter().enumerate() {
        let next = found[(k + 1) % found.len()];
        let gap = ((next + n - crest - 1) % n + 1) as f32 * found.len() as f32 / n as f32;
        gaps = [gaps[0].max(gap), gaps[1].min(gap)];
    }
    let garment = app.engine().scene().drape.garment().expect("worn");
    let twins = twins(&garment.positions);
    let mirror = Vec3::new(-1.0, 1.0, 1.0);
    let far = |(v, &t): (usize, &usize)| pos[v].distance(pos[t] * mirror);
    let apart = twins.iter().enumerate().map(far).fold(0.0, f32::max);
    // The wave at a vertex of the edge against the one at its twin; one of the two vertices of a
    // joint of the rings is not on the edge as followed.
    let place_of: HashMap<usize, usize> = (0..n).map(|k| (rim.outer[k] as usize, k)).collect();
    let waves_apart = (0..n)
        .filter_map(|k| {
            place_of
                .get(&twins[rim.outer[k] as usize])
                .map(|&image| (k, image))
        })
        .map(|(k, image)| (waves[k] - waves[image]).abs())
        .fold(0.0, f32::max);
    let (run, rest) = app.cloth_steps();
    let measured = Measured {
        crests: found.iter().map(|&k| (place(k), waves[k])).collect(),
        gaps,
        apart,
        waves_apart,
        steps: rest.unwrap_or(run),
        still: still && !app.cloth_given_up(),
    };
    (measured, rim, pos)
}

/// A line from `from` to `to` in the image `rgba`, two pixels wide.
fn line(rgba: &mut [u8], from: Vec2, to: Vec2, colour: [u8; 3]) {
    let steps = from.distance(to).ceil().max(1.0);
    let inside = |p: Vec2| p.cmpge(Vec2::ZERO).all() && p.x < WIDTH as f32 && p.y < HEIGHT as f32;
    let mut done = 0.0;
    while done <= steps {
        let point = from.lerp(to, done / steps);
        for thick in [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE] {
            let pixel = (point + thick).floor();
            if inside(pixel) {
                let at = 4 * (pixel.y as usize * WIDTH as usize + pixel.x as usize);
                rgba[at..at + 3].copy_from_slice(&colour);
            }
        }
        done += 1.0;
    }
}

/// The hem and the outer edge seen from above, the front at the bottom of the image, and the outer
/// edge mirrored in red: where the two sides differ the black and the red part.
fn plan(app: &App, path: &str, rim: &Rim, pos: &[Vec3]) {
    let mut rgba = vec![255_u8; (4 * WIDTH * HEIGHT) as usize];
    // The body cut at the height of the outer edge.
    let height = rim.outer.iter().map(|&v| pos[v as usize].y).sum::<f32>() / rim.outer.len() as f32;
    if let Some(field) = app.engine().scene().drape.field() {
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let p = Vec3::new(
                    (x as f32 - 0.5 * WIDTH as f32) / PX_PER_MM,
                    height,
                    (y as f32 - 0.5 * HEIGHT as f32) / PX_PER_MM,
                );
                if field.sample(p).0 < 0.0 {
                    let at = 4 * (y * WIDTH + x) as usize;
                    rgba[at..at + 3].copy_from_slice(&[225, 215, 200]);
                }
            }
        }
    }
    let to = |p: Vec3, mirror: f32| {
        Vec2::new(
            0.5 * WIDTH as f32 + mirror * p.x * PX_PER_MM,
            0.5 * HEIGHT as f32 + p.z * PX_PER_MM,
        )
    };
    let n = rim.outer.len();
    for k in 0..n {
        let [a, b] = [k, (k + 1) % n].map(|k| pos[rim.outer[k] as usize]);
        line(&mut rgba, to(a, -1.0), to(b, -1.0), [230, 60, 60]);
    }
    for k in 0..n {
        let [a, b] = [k, (k + 1) % n].map(|k| pos[rim.hem[k] as usize]);
        line(&mut rgba, to(a, 1.0), to(b, 1.0), [150, 150, 150]);
        let [a, b] = [k, (k + 1) % n].map(|k| pos[rim.outer[k] as usize]);
        line(&mut rgba, to(a, 1.0), to(b, 1.0), [0, 0, 0]);
    }
    // The middle of the body.
    let centre = |z: f32| to(Vec3::new(0.0, 0.0, z), 1.0);
    line(&mut rgba, centre(-340.0), centre(340.0), [200, 200, 255]);
    write_bmp(path, &rgba);
}

fn look(app: &mut App, clock: &mut Clock, folder: &str, name: &str) {
    // The hem is a quarter of the way up the body.
    let near = |view| Eye::near(view, 3.2, [0.5, 0.74]);
    let eyes = [
        ("front", near(ViewPreset::Front)),
        ("left", near(ViewPreset::Left)),
        ("back", near(ViewPreset::Back)),
        (
            "under",
            Eye {
                turn: [0.0, -260.0],
                ..Eye::near(ViewPreset::Front, 2.6, [0.5, 0.6])
            },
        ),
    ];
    for (what, eye) in eyes {
        let image = shot(app, clock, eye, BODY_GREY);
        write_bmp(&format!("{folder}/{name}-{what}.bmp"), &image);
    }
}

fn asked(name: &str) -> Option<Vec<String>> {
    let list = std::env::var(name).ok()?;
    Some(list.split(',').map(str::to_owned).collect())
}

/// The two sides of the body have the same flounce (`mou_sim::mirror`).
#[test]
fn the_flounce_falls_the_same_on_both_sides() {
    for (size, fabric) in HELD {
        let Some((app, _, still)) = worn(size, fabric) else {
            return;
        };
        assert!(
            app.cloth().expect("on the GPU").mirrors(),
            "{size} {fabric:?}: the two halves are not kept as one"
        );
        let (m, ..) = measure(&app, still);
        println!(
            "{size} {fabric:?}: {} steps, twins {:.2} mm, {} crests",
            m.steps,
            m.apart,
            m.crests.len()
        );
        assert!(m.still, "{size} {fabric:?}: never at rest");
        // Every vertex, those of the flounce too: its waves are then the same.
        assert!(m.apart <= TWIN_MM, "{size} {fabric:?}: {} mm", m.apart);
    }
}

#[test]
#[ignore = "a measure and photographs, written to MOU_WAVES_OUT"]
fn the_waves_of_the_flounce_are_counted() {
    let sizes = asked("MOU_SIZE");
    let fabrics = asked("MOU_FABRIC");
    let folder = std::env::var("MOU_WAVES_OUT")
        .ok()
        .filter(|f| !f.is_empty());
    let (mut even, mut cases) = (0, 0);
    for size in SIZES {
        if sizes
            .as_ref()
            .is_some_and(|s| !s.contains(&size.to_string()))
        {
            continue;
        }
        for fabric in FabricPreset::ALL {
            let key = format!("{fabric:?}").to_lowercase();
            if fabrics.as_ref().is_some_and(|f| !f.contains(&key)) {
                continue;
            }
            let Some((mut app, mut clock, still)) = worn(size, fabric) else {
                return;
            };
            if app.engine().scene().drape.flounce().is_none() {
                // The skirt alone: its hem from above.
                let ring = worn_rest::Ring::of(&app);
                let rim = Rim {
                    outer: ring.order.clone(),
                    hem: ring.order,
                };
                println!(
                    "{size} {key}: bare, still {still}, {:?} steps",
                    app.cloth_steps()
                );
                if let Some(folder) = &folder {
                    let name = format!("gonna-senza-{size}-{key}");
                    plan(
                        &app,
                        &format!("{folder}/{name}-plan.bmp"),
                        &rim,
                        &positions(&app),
                    );
                    look(&mut app, &mut clock, folder, &name);
                }
                continue;
            }
            let (m, rim, pos) = measure(&app, still);
            let list: Vec<String> = m
                .crests
                .iter()
                .map(|(at, out)| format!("{at}:{out:.0}"))
                .collect();
            cases += 1;
            even += u32::from(m.apart <= EVEN_MM);
            println!(
                "{size} {key}: {} {} steps, twins {:.1} mm, waves {:.1} mm, {} crests, gaps {:.2} to \
                 {:.2}: {}",
                if m.still { "still" } else { "MOVING" },
                m.steps,
                m.apart,
                m.waves_apart,
                m.crests.len(),
                m.gaps[1],
                m.gaps[0],
                list.join(" "),
            );
            if let Some(folder) = &folder {
                let name = format!("gonna-volant-{size}-{key}");
                plan(&app, &format!("{folder}/{name}-plan.bmp"), &rim, &pos);
                look(&mut app, &mut clock, folder, &name);
            }
        }
    }
    println!("{even} of {cases} within {EVEN_MM} mm of their mirror image");
}
