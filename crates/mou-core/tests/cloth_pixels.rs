//! The skin does not show through the garment (M4-T25, "pelle che non buca"): the golden
//! garments that are worn mirrored, at size 44, on the dress form ("Manichino") with 5 mm of
//! ease, fallen to rest in the product (`App`), seen from the front, the back and the side.
//! **No pixel of the body may be seen where the garment covers it.** `every_body` (ignored,
//! long) adds the form off, the ease at 0 and 20 mm, and the sizes 38 and 54.
//!
//! How a pixel is judged, without trusting the renderer that is under test:
//!
//! - the body is drawn in pure blue (the test hook `App::set_body_color`): a pixel whose red
//!   and green are zero shows the body and nothing else (the fabric is never without red;
//!   pixels at an edge, mixed by the multisampling, are not counted);
//! - the ray of the pixel (the camera of the engine) is cast on the CPU against the true skin
//!   and the garment at rest (read back from the GPU): a body pixel is a **fault** when the
//!   ray meets the garment before the skin, or less than [`POKE_MM`] after it. The garment
//!   lies outside the skin, so there it must be what is seen;
//! - the ray of the pixel goes through its centre, where the renderer does not look: it looks
//!   at the four samples of the multisampling ([`SAMPLES`]). Where the tip of a hem covers the
//!   centre and none of the samples, the body beside it is rightly what is seen. So a fault
//!   needs the garment in front of the skin at one sample as well, judged in the same way. The
//!   pixels this leaves out are printed ("beside an edge"). The one it was found on (wheel
//!   skirt at 44, from the back, D182) had the hem 111 mm in front of the leg, and no vertex
//!   of the garment less than 1.4 mm outside the skin.
//!
//! An arm in front of a bodice is not a fault: the ray goes through the whole arm before it
//! meets the bodice.
//!
//! The other way round, in the side view only, and printed without a threshold (review
//! M4-c-1, m3): the pixels that do not show the body alone where the ray meets the skin first
//! and the garment less than `BODY_DEPTH_UNDER_CLOTH_MM` behind it. There the renderer pushes
//! the body back behind the garment, so the garment is drawn over skin that stands in front of
//! it: an arm along the side of a skirt, a hand within 6 mm of the fabric. Pixels at the edge
//! of the body, mixed by the multisampling, are counted too.
//!
//! Every case prints a line with what it counted. Run them with
//!
//! ```text
//! cargo test -p mou-core --release --test cloth_pixels -- --nocapture
//! ```
//!
//! `MOU_PIXELS_DUMP=<folder>` writes every view as a BMP with the faults painted red.
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;

use std::fmt::Write as _;

use drape_app::{Clock, Skin, app_sized, gpu_or_skip, positions};
use glam::{Vec2, Vec3A};
use mou_core::{App, Command, DrapeState, Edit, ViewPreset};
use mou_math::Ray;
use mou_mesh::bvh::Bvh;
use mou_mesh::topology::Topology;
use mou_render::wgpu;
use mou_render::{BODY_DEPTH_UNDER_CLOTH_MM, FrameTarget, PhysicalSize};

const GONNA_PIEGA: &str = include_str!("../../../tests/golden/gonna-piega/project.json");
const CORPETTO_PIEGA: &str = include_str!("../../../tests/golden/corpetto-piega/project.json");
const GONNA_RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");
const CORPETTO_MANICA: &str = include_str!("../../../tests/golden/corpetto-manica/project.json");
const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

/// Side of the square image, px: some 5 mm of body a pixel.
const SIDE: u32 = 384;
/// The body as the test draws it, linear RGBA: pure blue.
const BODY_KEY: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
/// A garment met this little behind the skin along the ray still covers it, mm: skin that
/// stands through the fabric (a nipple, narrower than the 6 mm cell of the field the garment
/// collides with, D91), or fabric dipping under the skin between its vertices. Above the
/// 6 mm by which the renderer pushes the body back (`BODY_DEPTH_UNDER_CLOTH_MM`), below the
/// thickness of an arm in front of a bodice.
const POKE_MM: f32 = 10.0;
/// Where the four samples of a pixel are (`MSAA_SAMPLES`), as a part of its side: the standard
/// places of Vulkan and Direct3D 12, which Metal shares. Were they others, a fault would be
/// judged a third of a pixel, under 2 mm, from where the renderer looked.
const SAMPLES: [Vec2; 4] = [
    Vec2::new(0.375, 0.125),
    Vec2::new(0.875, 0.375),
    Vec2::new(0.125, 0.625),
    Vec2::new(0.625, 0.875),
];
/// Four steps a frame: the same rest, a test four times as short (as `drape_golden.rs`).
const SPEED: f32 = 4.0;
const VIEWS: [(ViewPreset, &str); 3] = [
    (ViewPreset::Front, "front"),
    (ViewPreset::Back, "back"),
    (ViewPreset::Left, "side"),
];

/// The body the garment is worn on: the size, the form ("Manichino") and the ease, mm.
#[derive(Clone, Copy, Debug)]
struct Body {
    size: u32,
    form: f32,
    ease: f32,
}

/// What one view counted.
#[derive(Debug, Default)]
struct View {
    /// Pixels that show the body and nothing else.
    body: usize,
    /// ... of which on covered skin: the faults.
    faults: usize,
    /// The deepest fault: how far behind the skin the garment is along the ray, mm.
    deepest: f32,
    /// Pixels not of the body alone where the skin is in front of the garment by less than
    /// [`BODY_DEPTH_UNDER_CLOTH_MM`]: the garment drawn over skin before it. Side view only.
    over_skin: usize,
    /// Body pixels whose centre alone is under the garment, and none of the samples.
    beside: usize,
}

/// How far behind the skin the garment is along `ray`, mm (below 0 in front of it), where it
/// covers the skin: met before it, or less than [`POKE_MM`] after it.
fn covered(skin: &Skin, cloth: &Skin, ray: &Ray) -> Option<f32> {
    let on_cloth = cloth.bvh.raycast(cloth.topo, cloth.pos, ray, f32::MAX)?;
    let on_skin = skin
        .bvh
        .raycast(skin.topo, skin.pos, ray, f32::MAX)
        .map_or(f32::MAX, |hit| hit.t);
    (on_cloth.t < on_skin + POKE_MM).then_some(on_cloth.t - on_skin)
}

fn read_pixels(app: &App) -> Vec<u8> {
    let FrameTarget::Offscreen(target) = app.target() else {
        unreachable!("the test draws offscreen")
    };
    let gpu = app.gpu();
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    target.copy_to_readback(&mut encoder);
    gpu.queue.submit([encoder.finish()]);
    pollster::block_on(target.read_pixels(gpu)).expect("readback")
}

/// Puts the garment on `json` on `body`, waits for it to rest.
fn worn(json: &str, body: Body) -> Option<(App, Clock)> {
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, json, PhysicalSize::new(SIDE, SIDE), body.size);
    app.set_drape_speed(SPEED);
    app.set_body_color(BODY_KEY);
    let engine = app.engine_mut();
    engine.submit(Command::Edit {
        edit: Edit::SetForm { amount: body.form },
        gesture: None,
    });
    engine.submit(Command::Edit {
        edit: Edit::SetEase { mm: body.ease },
        gesture: None,
    });
    engine.settle();
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    clock.until_still(&mut app);
    Some((app, clock))
}

/// Counts the body pixels and the faults of one view; with `dump`, writes the image.
fn look(
    app: &mut App,
    clock: &mut Clock,
    view: ViewPreset,
    skin: &Skin,
    cloth: &Skin,
    dump: Option<String>,
) -> View {
    let over_skin = view == ViewPreset::Left;
    app.engine_mut().submit(Command::CameraView { view });
    clock.frame(app);
    let mut pixels = read_pixels(app);
    let camera = *app.engine().camera();
    let viewport = Vec2::splat(SIDE as f32);
    let mut out = View::default();
    for y in 0..SIDE {
        for x in 0..SIDE {
            let i = ((y * SIDE + x) * 4) as usize;
            let [r, g, b] = [pixels[i], pixels[i + 1], pixels[i + 2]];
            let body_alone = r == 0 && g == 0 && b >= 24;
            if !body_alone && !over_skin {
                continue;
            }
            let ray = camera.pixel_ray(Vec2::new(x as f32 + 0.5, y as f32 + 0.5), viewport);
            if !body_alone {
                // The garment drawn where the skin stands just in front of it.
                let hits = cloth
                    .bvh
                    .raycast(cloth.topo, cloth.pos, &ray, f32::MAX)
                    .zip(skin.bvh.raycast(skin.topo, skin.pos, &ray, f32::MAX));
                if let Some((on_cloth, on_skin)) = hits
                    && on_skin.t < on_cloth.t
                    && on_cloth.t - on_skin.t < BODY_DEPTH_UNDER_CLOTH_MM
                {
                    out.over_skin += 1;
                }
                continue;
            }
            out.body += 1;
            let Some(deep) = covered(skin, cloth, &ray) else {
                continue;
            };
            let corner = Vec2::new(x as f32, y as f32);
            if !SAMPLES.iter().any(|&at| {
                let ray = camera.pixel_ray(corner + at, viewport);
                covered(skin, cloth, &ray).is_some()
            }) {
                out.beside += 1;
                continue;
            }
            out.faults += 1;
            out.deepest = out.deepest.max(deep);
            pixels[i..i + 3].copy_from_slice(&[255, 0, 0]);
        }
    }
    if let Some(path) = dump {
        write_bmp(&path, &pixels);
    }
    out
}

/// A 32-bit BMP of the RGBA rows, top row first.
fn write_bmp(path: &str, rgba: &[u8]) {
    let size = SIDE * SIDE * 4;
    let mut bytes = Vec::with_capacity(54 + size as usize);
    bytes.extend_from_slice(b"BM");
    for v in [54 + size, 0, 54, 40] {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes.extend_from_slice(&SIDE.cast_signed().to_le_bytes());
    bytes.extend_from_slice(&(-SIDE.cast_signed()).to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&32_u16.to_le_bytes());
    for v in [0, size, 2835, 2835, 0, 0] {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    for px in rgba.as_chunks::<4>().0 {
        bytes.extend_from_slice(&[px[2], px[1], px[0], 255]);
    }
    std::fs::write(path, bytes).expect("write the image");
}

/// One garment on one body: the three views; returns the faults of each.
fn case(what: &str, json: &str, body: Body) -> Option<[usize; 3]> {
    let (mut app, mut clock) = worn(json, body)?;
    assert_eq!(app.engine().drape_view().state, DrapeState::Still {});
    let cloth = positions(&app);
    let bodies = &app.engine().scene().body;
    let topo = bodies.topology().clone();
    let (skin_pos, skin_normals) = (
        bodies.skin_positions().to_vec(),
        bodies.skin_normals().to_vec(),
    );
    let (work_pos, work_normals) = (bodies.positions().to_vec(), bodies.normals().to_vec());
    let skin = Skin {
        topo: &topo,
        pos: &skin_pos,
        normals: &skin_normals,
        bvh: Bvh::build(&topo, &skin_pos),
    };
    let garment = app
        .engine()
        .scene()
        .drape
        .garment()
        .expect("the garment worn");
    // The widest seam pair: an open seam shows the inside of the garment, not the skin.
    let pairs = app.engine().scene().drape.sewing().pairs;
    let seam_max = garment
        .links
        .iter()
        .zip(&garment.link_source)
        .filter(|&(_, &source)| source < pairs)
        .map(|(link, _)| cloth[link.a as usize].distance(cloth[link.b as usize]))
        .fold(0.0_f32, f32::max);
    let triangles = garment.indices.as_chunks::<3>().0;
    let cloth_topo =
        Topology::from_triangles(cloth.len() as u32, triangles).expect("the garment is a mesh");
    let cloth_pos: Vec<Vec3A> = cloth.iter().map(|&p| Vec3A::from(p)).collect();
    let cloth_mesh = Skin {
        topo: &cloth_topo,
        pos: &cloth_pos,
        normals: &[],
        bvh: Bvh::build(&cloth_topo, &cloth_pos),
    };
    // How far the garment lies from the skin and from the working surface (form and ease).
    let working = Skin {
        topo: &topo,
        pos: &work_pos,
        normals: &work_normals,
        bvh: Bvh::build(&topo, &work_pos),
    };
    let (mut skin_min, mut work_min, mut inside) = (f32::MAX, f32::MAX, 0_usize);
    for &p in &cloth {
        if let Some(d) = skin.signed(p) {
            skin_min = skin_min.min(d);
        }
        if let Some(d) = working.signed(p) {
            work_min = work_min.min(d);
            inside += usize::from(d < 0.0);
        }
    }
    // The skin through the garment: a skin vertex with the garment under it along its normal.
    let mut through = 0.0_f32;
    for (&p, &n) in skin_pos.iter().zip(&skin_normals) {
        let ray = Ray {
            origin: p + n * 20.0,
            dir: -n,
        };
        if let Some(hit) = cloth_mesh.bvh.raycast(&cloth_topo, &cloth_pos, &ray, 40.0)
            && hit.t > 20.0
        {
            through = through.max(hit.t - 20.0);
        }
    }
    let dump = std::env::var("MOU_PIXELS_DUMP").ok();
    let mut faults = [0; 3];
    let mut said = String::new();
    let mut over_skin = 0;
    for (k, (view, name)) in VIEWS.into_iter().enumerate() {
        let file = dump.as_ref().map(|dir| {
            format!(
                "{dir}/{what}-{}-f{}-e{}-{name}.bmp",
                body.size, body.form, body.ease
            )
        });
        let seen = look(&mut app, &mut clock, view, &skin, &cloth_mesh, file);
        faults[k] = seen.faults;
        over_skin += seen.over_skin;
        let _ = write!(
            said,
            ", {name} {} of {} body px (deepest {:.2} mm, {} beside an edge)",
            seen.faults, seen.body, seen.deepest, seen.beside
        );
    }
    println!(
        "{what} {} form {} ease {} mm: garment from the skin {skin_min:.2} mm, from the working \
         surface {work_min:.2} mm ({inside} of {} vertices inside it), skin through the garment \
         {through:.2} mm, widest seam pair {seam_max:.2} mm{said}; garment over the skin less \
         than {BODY_DEPTH_UNDER_CLOTH_MM} mm in front of it, side {over_skin} px",
        body.size,
        body.form,
        body.ease,
        cloth.len(),
    );
    Some(faults)
}

const GOLDEN_BODY: Body = Body {
    size: 44,
    form: 1.0,
    ease: 5.0,
};

fn no_skin_through(what: &str, json: &str, body: Body) {
    if let Some(faults) = case(what, json, body) {
        assert_eq!(
            faults, [0; 3],
            "{what}: body pixels inside the garment (front, back, side)"
        );
    }
}

#[test]
fn gonna_piega() {
    no_skin_through("gonna-piega", GONNA_PIEGA, GOLDEN_BODY);
}

#[test]
fn corpetto_piega() {
    no_skin_through("corpetto-piega", CORPETTO_PIEGA, GOLDEN_BODY);
}

#[test]
fn gonna_ruota() {
    no_skin_through("gonna-ruota", GONNA_RUOTA, GOLDEN_BODY);
}

#[test]
fn corpetto_manica() {
    no_skin_through("corpetto-manica", CORPETTO_MANICA, GOLDEN_BODY);
}

#[test]
fn abito() {
    no_skin_through("abito", ABITO, GOLDEN_BODY);
}

/// The bodies the user switches to while looking at the garment: "Manichino" on and off, the
/// ease at 0, 5 and 20 mm (the dress), and the sizes at the ends with the bust (the bodice
/// with a sleeve and the dress). Long: run it by hand with `--ignored`.
#[test]
#[ignore = "long: every body the user can switch to"]
fn every_body() {
    let mut failed = Vec::new();
    for form in [0.0, 1.0] {
        for ease in [0.0, 5.0, 20.0] {
            let body = Body {
                size: 44,
                form,
                ease,
            };
            if case("abito", ABITO, body).is_some_and(|f| f != [0; 3]) {
                failed.push(format!("abito {body:?}"));
            }
        }
    }
    for size in [38, 54] {
        let body = Body {
            size,
            ..GOLDEN_BODY
        };
        for (what, json) in [("corpetto-manica", CORPETTO_MANICA), ("abito", ABITO)] {
            if case(what, json, body).is_some_and(|f| f != [0; 3]) {
                failed.push(format!("{what} {body:?}"));
            }
        }
    }
    assert!(
        failed.is_empty(),
        "body pixels inside the garment: {failed:?}"
    );
}

/// The five garments at the ends of the sizes, 38 and 54 (M4-T29, criterion 2 on the five
/// garments at three sizes): size 44 is the five tests above, the form is on and the ease is
/// 5 mm. `every_body` has two of the ten.
#[test]
fn every_garment_at_the_ends() {
    let mut failed = Vec::new();
    for size in [38, 54] {
        let body = Body {
            size,
            ..GOLDEN_BODY
        };
        for (what, json) in [
            ("gonna-piega", GONNA_PIEGA),
            ("corpetto-piega", CORPETTO_PIEGA),
            ("gonna-ruota", GONNA_RUOTA),
            ("corpetto-manica", CORPETTO_MANICA),
            ("abito", ABITO),
        ] {
            if case(what, json, body).is_some_and(|f| f != [0; 3]) {
                failed.push(format!("{what} {size}"));
            }
        }
    }
    assert!(
        failed.is_empty(),
        "body pixels inside the garment: {failed:?}"
    );
}
