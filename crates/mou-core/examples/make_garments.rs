//! The trousers, the bodice with a long sleeve, the jumpsuit and the long dress (M7), the shirt (M10): writes their documents in
//! `tests/golden/`, and tries them as a person does: flattened, printed and worn at the nine
//! sizes, with pictures to look at.
//!
//! ```text
//! cargo run -p mou-core --release --example make_garments                  # writes tests/golden/
//! cargo run -p mou-core --release --example make_garments -- --prove DIR   # numbers and pictures (then the garments, or all)
//! ```
//!
//! The recipes are in `tests/common/long_garments.rs`, the checks in `tests/long_garments.rs`,
//! what was tried and why in `docs/plans/M7-capi-note.md`.
#![allow(clippy::cast_precision_loss)]

#[allow(dead_code)]
#[path = "../tests/common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "../tests/common/leg_shape.rs"]
mod leg_shape;
#[allow(dead_code)]
#[path = "../tests/common/long_garments.rs"]
mod long_garments;
#[allow(dead_code)]
#[path = "make_golden.rs"]
mod make_golden;

use std::path::{Path, PathBuf};

use drape_app::{Clock, Skin};
use glam::{Vec3, Vec3A};
use long_garments::{
    JUMPSUIT_DIR, LONG_DRESS_DIR, LONG_SLEEVE_DIR, SHIRT_DIR, TROUSERS_DIR, foot, hand, jumpsuit,
    long_dress, long_sleeve, panelled_dress, shirt, trousers,
};
use make_golden::{document_json, golden_dir};
use mou_core::{App, Command, DrapeState, Engine, GestureId, LandmarkKey, Paper, ViewPreset};
use mou_mesh::bvh::Bvh;
use mou_render::PhysicalSize;

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

/// Where on the body the piece pulls most, has most to spare, and is turned over.
fn where_it_pulls(e: &Engine, id: mou_core::PieceId) {
    let pattern = &e.scene().pattern;
    let (Some(flat), Some(mesh)) = (pattern.flat(id), pattern.mesh(id)) else {
        return;
    };
    let body = &e.scene().body;
    let at = |face: u32| {
        let parent = mesh.parent[face as usize];
        let sum = body
            .topology()
            .face_vertices(parent)
            .iter()
            .map(|v| body.positions()[v.index()])
            .sum::<Vec3A>();
        (sum / 3.0).round()
    };
    println!(
        "      tira at {}, avanza at {}, {:?}",
        at(flat.tight_face),
        at(flat.loose_face),
        match flat.issue {
            Some(mou_pattern::flatten::checks::FlattenIssue::Flipped { faces, face }) => {
                Some((faces, at(face)))
            }
            _ => None,
        }
    );
}

/// The pieces of `e` flat side by side, red where the pattern is longer than the body, blue
/// where it is shorter (full at 15%), as an SVG.
fn strain_svg(e: &Engine, file: &Path) {
    use std::fmt::Write as _;
    let mut svg = String::new();
    let mut across = 0.0;
    for piece in e.document().pieces.iter() {
        let pattern = &e.scene().pattern;
        let (Some(flat), Some(mesh)) = (pattern.flat(piece.id), pattern.mesh(piece.id)) else {
            continue;
        };
        let low = flat.uv.iter().fold(glam::DVec2::MAX, |a, &b| a.min(b));
        let high = flat.uv.iter().fold(glam::DVec2::MIN, |a, &b| a.max(b));
        for (triangle, sigma) in mesh.topo.triangles().iter().zip(&flat.sigma) {
            let (long, short) = (sigma[0] - 1.0, 1.0 - sigma[1]);
            let fade = 255.0 * (1.0 - (long.max(short) / 0.15).clamp(0.0, 1.0));
            let colour = if long >= short {
                format!("rgb(255,{fade:.0},{fade:.0})")
            } else {
                format!("rgb({fade:.0},{fade:.0},255)")
            };
            svg.push_str("<polygon points=\"");
            for &v in triangle {
                let p = flat.uv[v as usize];
                write!(svg, "{:.1},{:.1} ", across + p.x - low.x, high.y - p.y).expect("a string");
            }
            writeln!(svg, "\" fill=\"{colour}\"/>").expect("a string");
        }
        across += high.x - low.x + 40.0;
    }
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1200\" height=\"1200\" \
         viewBox=\"-20 -20 1200 1200\"><rect x=\"-20\" y=\"-20\" width=\"1200\" height=\"1200\" \
         fill=\"#ddd\"/>{svg}</svg>"
    );
    std::fs::write(file, svg).expect("written");
}

/// The pattern of `e`: a line per piece, the worst seam, the PDF.
fn flat(e: &mut Engine, what: &str, base: &Path) {
    let status: Vec<String> = e
        .document()
        .pieces
        .iter()
        .map(|p| format!("{} {:?}", p.name, e.scene().pieces.status(p.id)))
        .collect();
    println!("{what}: {}", status.join(", "));
    let view = e.scene().pattern.view().clone();
    for p in &view.pieces {
        let name = e.document().pieces.get(p.id).map_or("?", |p| p.name);
        println!(
            "    {name}: issue {:?}, tira {:.1}%, avanza {:.1}%, refused {:?}",
            p.issue, p.tight_pct, p.loose_pct, p.refused
        );
        where_it_pulls(e, p.id);
    }
    let worst = view
        .seams
        .iter()
        .map(|s| {
            let sewn = (s.sewn_mm[1] - s.sewn_mm[0]).abs();
            sewn.max(s.diff_mm.map_or(0.0, f64::abs))
        })
        .fold(0.0, f64::max);
    let lines = &e.document().lines;
    let lengths: Vec<String> = lines
        .curve_ids()
        .iter()
        .map(|&id| {
            format!(
                "{:.0}",
                e.scene()
                    .curves
                    .get(id)
                    .map_or(0.0, mou_core::DerivedCurve::length_mm)
            )
        })
        .collect();
    println!(
        "    lines {}; foot {:.0}, hand {:?}",
        lengths.join(" "),
        foot(e),
        hand(e)
    );
    println!("    {} seams, the worst {worst:.3} mm", view.seams.len());
    for paper in [Paper::A4, Paper::A0] {
        e.submit(Command::PreviewPrint {
            paper: Some(paper),
            sizes: Box::default(),
        });
        e.settle();
        let pages = e.scene().pattern.view().pages.clone();
        if let Some(pages) = pages {
            let loud: Vec<_> = pages.warnings.iter().filter(|w| !w.is_note()).collect();
            println!(
                "    {paper:?}: {} sheets, blocked {:?}, warnings {loud:?}",
                pages.sheets.len(),
                pages.blocked
            );
        }
        e.submit(Command::ExportPdf {
            paper,
            title: None,
            sizes: Box::default(),
        });
        e.process();
        let bytes = e.take_export();
        if bytes.starts_with(b"%PDF-") {
            let tag = if paper == Paper::A4 { "a4" } else { "a0" };
            let file = PathBuf::from(format!("{}-{tag}.pdf", base.display()));
            std::fs::write(file, &bytes).expect("written");
        } else {
            println!("    {paper:?}: NO PDF");
        }
    }
    e.submit(Command::PreviewPrint {
        paper: None,
        sizes: Box::default(),
    });
    e.settle();
}

fn shoot(app: &mut App, clock: &mut Clock, focus: Vec3, zoom: f32, out: &Path) {
    let gpu = app.gpu().clone();
    for (view, name) in [
        (ViewPreset::Front, "davanti"),
        (ViewPreset::Front, "trequarti"),
        (ViewPreset::Left, "fianco"),
        (ViewPreset::Back, "dietro"),
    ] {
        app.engine_mut().submit(Command::CameraView { view });
        for _ in 0..60 {
            clock.frame(app);
        }
        let engine = app.engine_mut();
        if name == "trequarti" {
            engine.submit(Command::CameraOrbit {
                dx_px: 110.0,
                dy_px: 0.0,
            });
        }
        let centre = engine.viewport().size_css() * 0.5;
        engine.submit(Command::CameraZoom {
            factor: zoom,
            x_px: centre.x,
            y_px: centre.y,
        });
        clock.frame(app);
        let engine = app.engine_mut();
        let view_proj = engine.camera().proj(engine.viewport().aspect()) * engine.camera().view();
        let size = engine.viewport().size_css();
        if let Some((at, _)) = mou_math::project_to_px(view_proj, focus, size) {
            engine.submit(Command::CameraPan {
                dx_px: centre.x - at.x,
                dy_px: centre.y - at.y,
            });
        }
        clock.frame(app);
        clock.frame(app);
        let mou_render::FrameTarget::Offscreen(target) = app.target() else {
            unreachable!("offscreen")
        };
        let mut encoder = gpu
            .device
            .create_command_encoder(&mou_render::wgpu::CommandEncoderDescriptor::default());
        target.copy_to_readback(&mut encoder);
        gpu.queue.submit([encoder.finish()]);
        let pixels = pollster::block_on(target.read_pixels(&gpu)).expect("pixels");
        let file = out.with_file_name(format!(
            "{}-{name}.png",
            out.file_name().expect("a name").to_string_lossy()
        ));
        make_golden::render::write_png(&file, PhysicalSize::new(800, 1000), &pixels)
            .expect("written");
    }
}

/// Drops the garment on the body: rest, seams, skin; pictures in `out`.
fn fall(json: &str, size: u32, focus: Vec3, zoom: f32, out: &Path) {
    let Some(gpu) = drape_app::gpu_or_skip() else {
        return;
    };
    let mut app = drape_app::app_sized(gpu, json, PhysicalSize::new(800, 1000), size);
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    let mut still = None;
    let mut last = DrapeState::Off {};
    for frame in 1..=3600u32 {
        clock.frame(&mut app);
        last = app.engine().drape_view().state;
        if matches!(last, DrapeState::Unavailable { .. }) {
            println!("    Addosso: {last:?}");
            return;
        }
        if last == (DrapeState::Still {}) {
            still = Some(frame);
            break;
        }
    }
    let pos = drape_app::positions(&app);
    let scene = app.engine().scene();
    let garment = scene.drape.garment().expect("worn");
    let pairs = scene.drape.sewing().pairs;
    let mut open: Vec<(f32, Vec3)> = garment
        .links
        .iter()
        .zip(&garment.link_source)
        .filter(|(_, source)| **source < pairs)
        .map(|(l, _)| {
            let (a, b) = (pos[l.a as usize], pos[l.b as usize]);
            (a.distance(b), a)
        })
        .collect();
    open.sort_by(|a, b| b.0.total_cmp(&a.0));
    let body = &scene.body;
    let skin = Skin {
        topo: body.topology(),
        pos: body.skin_positions(),
        normals: body.skin_normals(),
        bvh: Bvh::build(body.topology(), body.skin_positions()),
    };
    let (mut nearest, mut under, mut near) = ((f32::MAX, Vec3::ZERO), 0, 0);
    for &p in &pos {
        if let Some(d) = skin.signed(p) {
            if d < nearest.0 {
                nearest = (d, p);
            }
            under += usize::from(d < 0.0);
            near += usize::from(d < 0.5);
        }
    }
    let low = pos.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    let high = pos.iter().map(|p| p.y).fold(f32::MIN, f32::max);
    println!(
        "    Addosso: {last:?} after {still:?} frames, steps {:?}, {} vertices, finite {}",
        app.cloth_steps().1,
        pos.len(),
        pos.iter().all(|p| p.is_finite())
    );
    println!(
        "    seams: widest {:.2} mm at {:.0}, {} of {} over 1 mm; skin: nearest {:.2} mm at {:.0}, {under} under, {near} nearer than 0.5; y {low:.0}..{high:.0}",
        open[0].0,
        open[0].1,
        open.iter().filter(|o| o.0 > 1.0).count(),
        open.len(),
        nearest.0,
        nearest.1,
    );
    let crotch = body.landmark(LandmarkKey::Crotch).y;
    let (corner, at) = leg_shape::silhouette_corner(&pos);
    println!(
        "    corner of the leg {corner:.1} degrees at {at:.0}, crotch creased {:.1}, starts crossed {}",
        leg_shape::creased_at_crotch(&pos, &garment.indices, crotch),
        scene.drape.pose_crosses()
    );
    shoot(&mut app, &mut clock, focus, zoom, out);
}

/// The garment of `e` at the nine sizes: numbers on the terminal, PDFs and pictures in `out`.
fn prove(e: &mut Engine, name: &str, focus: Vec3, zoom: f32, out: &Path) {
    let json = document_json(e.document());
    for (gesture, size) in (700..).zip(SIZES) {
        e.submit(Command::ApplySize {
            size,
            gesture: GestureId(gesture),
        });
        e.settle();
        let base = out.join(format!("{name}-{size}"));
        flat(e, &format!("{name} {size}"), &base);
        println!("    foot {:.0} mm, hand {:.0} mm", foot(e), hand(e));
        strain_svg(e, &base.with_extension("svg"));
        fall(&json, size, focus, zoom, &base);
    }
}

/// A garment: its directory, its recipe, where to look at it and how near.
type Garment = (&'static str, fn() -> Engine, Vec3, f32);

const GARMENTS: [Garment; 5] = [
    (
        TROUSERS_DIR,
        || trousers().0,
        Vec3::new(0.0, 560.0, 0.0),
        1.4,
    ),
    (
        LONG_SLEEVE_DIR,
        || long_sleeve().0,
        Vec3::new(0.0, 1150.0, 50.0),
        1.9,
    ),
    (
        JUMPSUIT_DIR,
        || jumpsuit().0,
        Vec3::new(0.0, 760.0, 0.0),
        1.1,
    ),
    (
        LONG_DRESS_DIR,
        || long_dress().0,
        Vec3::new(0.0, 760.0, 0.0),
        1.1,
    ),
    (SHIRT_DIR, || shirt().0, Vec3::new(0.0, 1060.0, 30.0), 1.6),
];

/// Tried and not a golden: only `--prove abito-otto-teli` makes it.
const TRIED: [Garment; 1] = [(
    "abito-otto-teli",
    || panelled_dress().0,
    Vec3::new(0.0, 760.0, 0.0),
    1.1,
)];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {
            for (name, recipe, ..) in GARMENTS {
                let dir = golden_dir().join(name);
                std::fs::create_dir_all(&dir).expect("a directory");
                let file = dir.join("project.json");
                std::fs::write(&file, document_json(recipe().document())).expect("written");
                println!("wrote {}", file.display());
            }
        }
        ["--prove", dir, ref only @ ..] => {
            let out = PathBuf::from(dir);
            std::fs::create_dir_all(&out).expect("a directory");
            for (name, recipe, focus, zoom) in GARMENTS {
                if only.is_empty() || only.contains(&name) {
                    prove(&mut recipe(), name, focus, zoom, &out);
                }
            }
            for (name, recipe, focus, zoom) in TRIED {
                if only.contains(&name) {
                    prove(&mut recipe(), name, focus, zoom, &out);
                }
            }
        }
        _ => panic!("usage: make_garments [--prove DIR [GARMENT...]]"),
    }
}
