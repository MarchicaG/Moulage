//! Draws one frame of the real [`App`] offscreen and writes it as a PNG.
//!
//! ```text
//! cargo run -p mou-core --release --example snapshot -- --view front --out target/mou-body/app-front.png [--taglia N] [--size WxH] [--orbit DX,DY] [--pan DX,DY] [--zoom F] [--mode body|lines|pieces|pattern] [--demo-lines] [--golden gonna|corpetto] [--mirror] [--form F] [--highlight KEY]
//! ```
//!
//! The frame is exactly what the app shows with the given preset view: the body of the default
//! size, or of `--taglia` (applied as the size chips do), framed by the engine's camera. `--orbit`, `--pan` and `--zoom` send the same camera commands
//! as the UI afterwards (CSS px, zoom about the canvas centre). Size defaults to 1280×720.
//!
//! The PNG is written uncompressed (stored deflate blocks): no image dependency for a debug
//! tool. The lines are those of the app: in the lines mode (`--mode lines`) the body's
//! reference lines and the nodes, in both modes the curves of the document and the ring of
//! the measurement given with `--highlight` (`waist`, `bust`...). `--demo-lines` draws two
//! princess lines and a waist line on the body, built from its references as the line tool
//! would, before the size is applied: they show how lines follow the body across sizes.
//! `--golden` opens a reference garment of `tests/golden/` as the UI does (`loadDocument`),
//! before the size; `--form` then sets the tailoring form (0: the skin, 1: the dress form).
//! `--mirror` opens it with the mirror on (M3-T15): the half garment and its reflection, the
//! middle line in the cut. A new engine has the mirror on; the reference garments have it off.

#[path = "../tests/common/lines.rs"]
mod lines;

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use mou_core::{App, Command, Edit, GestureId, Measurement, Mode, RefLineKey, ViewPreset};
use mou_render::wgpu;
use mou_render::{FrameTarget, Gpu, GpuRequest, OffscreenTarget, PhysicalSize};

const DEFAULT_SIZE: PhysicalSize = PhysicalSize::new(1280, 720);

struct Args {
    view: ViewPreset,
    size_it: Option<u32>,
    out: PathBuf,
    size: PhysicalSize,
    orbit: Option<(f32, f32)>,
    pan: Option<(f32, f32)>,
    zoom: Option<f32>,
    mode: Mode,
    demo_lines: bool,
    golden: Option<String>,
    mirror: bool,
    form: Option<f32>,
    highlight: Option<Measurement>,
}

const USAGE: &str = "usage: snapshot --out <file.png> [--view front|back|left|right] [--taglia N] [--size WxH] [--orbit DX,DY] [--pan DX,DY] [--zoom F] [--mode body|lines|pieces|pattern] [--demo-lines] [--golden gonna|corpetto] [--mirror] [--form F] [--highlight KEY]";

fn parse_args() -> Result<Args, String> {
    let mut view = ViewPreset::Front;
    let mut size_it = None;
    let mut out = None;
    let mut size = DEFAULT_SIZE;
    let mut orbit = None;
    let mut pan = None;
    let mut zoom = None;
    let mut mode = Mode::Body;
    let mut demo_lines = false;
    let mut golden = None;
    let mut mirror = false;
    let mut form = None;
    let mut highlight = None;
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--view" => {
                view = match value()?.as_str() {
                    "front" => ViewPreset::Front,
                    "back" => ViewPreset::Back,
                    "left" => ViewPreset::Left,
                    "right" => ViewPreset::Right,
                    other => return Err(format!("unknown view {other}")),
                }
            }
            "--out" => out = Some(PathBuf::from(value()?)),
            "--taglia" => {
                let v = value()?;
                size_it = Some(v.parse().map_err(|e| format!("taglia {v}: {e}"))?);
            }
            "--size" => {
                let v = value()?;
                let (w, h) = v.split_once('x').ok_or(format!("bad size {v}"))?;
                let parse = |s: &str| s.parse::<u32>().ok().filter(|&n| n > 0);
                size = PhysicalSize::new(
                    parse(w).ok_or(format!("bad size {v}"))?,
                    parse(h).ok_or(format!("bad size {v}"))?,
                );
            }
            "--orbit" => {
                let v = value()?;
                let (dx, dy) = v.split_once(',').ok_or(format!("bad orbit {v}"))?;
                let parse = |s: &str| s.parse::<f32>().map_err(|e| format!("orbit {v}: {e}"));
                orbit = Some((parse(dx)?, parse(dy)?));
            }
            "--pan" => {
                let v = value()?;
                let (dx, dy) = v.split_once(',').ok_or(format!("bad pan {v}"))?;
                let parse = |s: &str| s.parse::<f32>().map_err(|e| format!("pan {v}: {e}"));
                pan = Some((parse(dx)?, parse(dy)?));
            }
            "--zoom" => {
                let v = value()?;
                zoom = Some(v.parse().map_err(|e| format!("zoom {v}: {e}"))?);
            }
            "--mode" => {
                mode = match value()?.as_str() {
                    "body" => Mode::Body,
                    "lines" => Mode::Lines,
                    "pieces" => Mode::Pieces,
                    "pattern" => Mode::Pattern,
                    other => return Err(format!("unknown mode {other}")),
                }
            }
            "--demo-lines" => demo_lines = true,
            "--golden" => golden = Some(value()?),
            "--mirror" => mirror = true,
            "--form" => {
                let v = value()?;
                form = Some(v.parse().map_err(|e| format!("form {v}: {e}"))?);
            }
            "--highlight" => {
                let v = value()?;
                let key = serde_json::from_str(&format!("\"{v}\""))
                    .map_err(|e| format!("measurement {v}: {e}"))?;
                highlight = Some(key);
            }
            "-h" | "--help" => return Err(USAGE.into()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(Args {
        view,
        size_it,
        out: out.ok_or("--out is required")?,
        size,
        orbit,
        pan,
        zoom,
        mode,
        demo_lines,
        golden,
        mirror,
        form,
        highlight,
    })
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(msg) => {
            eprintln!("{msg}\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The document of the reference garment `name`, with the mirror on if `mirror`.
fn golden_json(name: &str, mirror: bool) -> Result<String, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !mirror {
        return Ok(json);
    }
    let mut doc: mou_core::Document =
        serde_json::from_str(&json).map_err(|e| format!("{}: {e}", path.display()))?;
    doc.symmetry = true;
    serde_json::to_string(&doc).map_err(|e| e.to_string())
}

fn run(args: &Args) -> Result<(), String> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let gpu = pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default()))
        .map_err(|e| e.to_string())?;
    let target = FrameTarget::Offscreen(OffscreenTarget::new(&gpu, args.size));
    let mut app = App::new(gpu.clone(), target, args.size);
    let engine = app.engine_mut();
    engine.submit(Command::SetMode { mode: args.mode });
    engine.submit(Command::HighlightMeasurement {
        key: args.highlight,
    });
    if let Some(name) = &args.golden {
        let json = golden_json(name, args.mirror)?;
        engine.submit(Command::LoadDocument { json });
    }
    if args.demo_lines {
        lines::princess(engine, true);
        lines::princess(engine, false);
        lines::girth(engine, RefLineKey::Waist, 8);
    }
    if let Some(amount) = args.form {
        engine.submit(Command::Edit {
            edit: Edit::SetForm { amount },
            gesture: None,
        });
    }
    if let Some(size) = args.size_it {
        app.engine_mut().submit(Command::ApplySize {
            size,
            gesture: GestureId(1),
        });
    }
    app.engine_mut()
        .submit(Command::CameraView { view: args.view });
    if let Some((dx_px, dy_px)) = args.orbit {
        app.engine_mut()
            .submit(Command::CameraOrbit { dx_px, dy_px });
    }
    if let Some((dx_px, dy_px)) = args.pan {
        app.engine_mut().submit(Command::CameraPan { dx_px, dy_px });
    }
    if let Some(factor) = args.zoom {
        let centre = app.engine().viewport().size_css() * 0.5;
        app.engine_mut().submit(Command::CameraZoom {
            factor,
            x_px: centre.x,
            y_px: centre.y,
        });
    }
    let mut t = 0.0;
    loop {
        let outcome = app.frame(t);
        if let Some(json) = outcome.update_json
            && json.contains("commandRejected")
        {
            return Err(format!("a command was rejected: {json}"));
        }
        let rendered = outcome.rendered;
        // Curves recomputed after the new size within the cap of D27, and pieces flattened:
        // draw the exact ones.
        if app.engine().curves_pending() == 0 && app.engine().pattern_pending() == 0 {
            if !rendered {
                return Err("the frame was not drawn".into());
            }
            break;
        }
        t += 16.0;
    }
    let FrameTarget::Offscreen(target) = app.target() else {
        unreachable!("offscreen target")
    };
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    target.copy_to_readback(&mut encoder);
    gpu.queue.submit([encoder.finish()]);
    let pixels = pollster::block_on(target.read_pixels(&gpu)).map_err(|e| e.to_string())?;

    if let Some(dir) = args.out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    write_png(&args.out, args.size, &pixels).map_err(|e| format!("{}: {e}", args.out.display()))?;
    let camera = app.engine().camera();
    let body = &app.engine().scene().body;
    println!(
        "wrote {} ({}x{}, {:?}, size {:?}, height {:.0} mm, hips {:.0} mm): eye {:.0}, target {:.0}, distance {:.0} mm",
        args.out.display(),
        args.size.width,
        args.size.height,
        args.view,
        args.size_it,
        body.actual_mm(Measurement::Height),
        body.actual_mm(Measurement::Hips),
        camera.eye(),
        camera.target,
        camera.distance_mm
    );
    Ok(())
}

/// RGBA8 sRGB pixels, rows top to bottom, as a PNG with stored (uncompressed) deflate blocks.
fn write_png(path: &Path, size: PhysicalSize, rgba: &[u8]) -> std::io::Result<()> {
    let row = size.width as usize * 4;
    // Filter byte 0 (none) before each row.
    let mut raw = Vec::with_capacity((row + 1) * size.height as usize);
    for line in rgba.chunks_exact(row) {
        raw.push(0);
        raw.extend_from_slice(line);
    }

    let mut zlib = vec![0x78, 0x01];
    let mut blocks = raw.chunks(0xffff).peekable();
    while let Some(block) = blocks.next() {
        zlib.push(u8::from(blocks.peek().is_none()));
        let len = u16::try_from(block.len()).expect("block of at most 65535 bytes");
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&size.width.to_be_bytes());
    ihdr.extend_from_slice(&size.height.to_be_bytes());
    // 8 bits, RGBA, deflate, adaptive filtering, no interlace.
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);

    let mut file = BufWriter::new(File::create(path)?);
    file.write_all(b"\x89PNG\r\n\x1a\n")?;
    chunk(&mut file, *b"IHDR", &ihdr)?;
    // sRGB, perceptual intent.
    chunk(&mut file, *b"sRGB", &[0])?;
    chunk(&mut file, *b"IDAT", &zlib)?;
    chunk(&mut file, *b"IEND", &[])?;
    file.flush()
}

fn chunk(out: &mut impl Write, kind: [u8; 4], data: &[u8]) -> std::io::Result<()> {
    let len = u32::try_from(data.len()).map_err(std::io::Error::other)?;
    out.write_all(&len.to_be_bytes())?;
    out.write_all(&kind)?;
    out.write_all(data)?;
    let mut crc = crc32_update(0xffff_ffff, &kind);
    crc = crc32_update(crc, data);
    out.write_all(&(!crc).to_be_bytes())
}

fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    crc
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= 65_521;
        b %= 65_521;
    }
    (b << 16) | a
}
