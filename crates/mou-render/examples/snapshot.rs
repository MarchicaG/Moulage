//! Renders a scene file offscreen to a PNG, framing the scene automatically, and prints the
//! GPU time of the `main` pass.
//!
//! ```text
//! cargo run -p mou-render --example snapshot -- <scene.bin> <out.png> [--view front|back|left|right|three-quarter] [--size WxH] [--mirror] [--unmirrored N]
//! cargo run -p mou-render --example snapshot -- --demo <scene.bin>
//! ```
//!
//! `--mirror` draws the reflected half of lines and pieces (M3-T12), except the first `N`
//! line instances with `--unmirrored N` (the demo's waist ring is its first 96).
//! `three-quarter` looks from the body's front right, where the reflected half is.
//!
//! Scene format (little-endian): the 9 bytes `MOUSCENE1`; three `u32`: vertices, indices,
//! line instances; positions then normals, 4 `f32` per vertex; indices `u32`; line
//! instances of 32 bytes ([`LineInstance`]).
//!
//! `MOUSCENE2` adds pieces: two more `u32` in the header, piece vertices and piece indices;
//! after the lines, piece positions and normals (4 `f32` per vertex), colours (4 `u8` per
//! vertex, straight alpha) and indices `u32` ([`PieceBuffers`]).
//!
//! `--demo` writes a test scene instead (`MOUSCENE2`): a smooth torso with a head, a waist
//! ring, a centre front line, a back line, a few nodes and two pieces (one opaque, one
//! translucent), all lying on the surface.

use std::f32::consts::{PI, TAU};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use glam::Vec3;
use mou_render::wgpu;
use mou_render::{
    BodyBuffers, FrameCx, FrameInput, Gpu, GpuRequest, GpuTimers, LINE_BUFFER_USAGES,
    LINE_INSTANCE_SIZE, LineBuffers, LineInstance, OffscreenTarget, PhysicalSize, PieceBuffers,
    Renderer, WgpuRenderer,
};

const MAGIC_V1: &[u8; 9] = b"MOUSCENE1";
const MAGIC_V2: &[u8; 9] = b"MOUSCENE2";
const DEFAULT_SIZE: PhysicalSize = PhysicalSize::new(1280, 720);
const FOV_Y_DEG: f32 = 30.0;
/// Frames drawn before reading the GPU time: the timers lag by a few frames.
const TIMED_FRAMES: u32 = 30;
const BACKGROUND: [f32; 4] = [0.02, 0.025, 0.03, 1.0];

#[derive(Default)]
struct Scene {
    positions: Vec<[f32; 4]>,
    normals: Vec<[f32; 4]>,
    indices: Vec<u32>,
    lines: Vec<LineInstance>,
    piece_positions: Vec<[f32; 4]>,
    piece_normals: Vec<[f32; 4]>,
    piece_colors: Vec<[u8; 4]>,
    piece_indices: Vec<u32>,
}

#[derive(Clone, Copy)]
enum View {
    Front,
    Back,
    Left,
    Right,
    ThreeQuarter,
}

impl View {
    /// Direction from the scene centre to the eye (D15: +Z front, +X the body's left).
    fn eye_dir(self) -> Vec3 {
        match self {
            Self::Front => Vec3::Z,
            Self::Back => -Vec3::Z,
            Self::Left => Vec3::X,
            Self::Right => -Vec3::X,
            Self::ThreeQuarter => Vec3::new(-1.0, 0.0, 1.0).normalize(),
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            eprintln!(
                "usage: snapshot <scene.bin> <out.png> [--view front|back|left|right|three-quarter] [--size WxH] [--mirror] [--unmirrored N]\n       snapshot --demo <scene.bin>"
            );
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    if args.first().map(String::as_str) == Some("--demo") {
        let path = args.get(1).ok_or("--demo needs an output path")?;
        let scene = demo_scene();
        write_scene(Path::new(path), &scene).map_err(|e| format!("{path}: {e}"))?;
        println!(
            "wrote {path}: {} vertices, {} triangles, {} line instances, {} piece triangles",
            scene.positions.len(),
            scene.indices.len() / 3,
            scene.lines.len(),
            scene.piece_indices.len() / 3
        );
        return Ok(());
    }

    let mut positional = Vec::new();
    let mut view = View::Front;
    let mut size = DEFAULT_SIZE;
    let mut mirror = Mirror::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--view" => {
                view = match it.next().map(String::as_str) {
                    Some("front") => View::Front,
                    Some("back") => View::Back,
                    Some("left") => View::Left,
                    Some("right") => View::Right,
                    Some("three-quarter") => View::ThreeQuarter,
                    other => return Err(format!("unknown view {other:?}")),
                }
            }
            "--size" => {
                let value = it.next().ok_or("--size needs WxH")?;
                size = parse_size(value).ok_or_else(|| format!("bad size {value:?}"))?;
            }
            "--mirror" => mirror.on = true,
            "--unmirrored" => {
                let value = it.next().ok_or("--unmirrored needs a count")?;
                mirror.unmirrored = value.parse().map_err(|_| format!("bad count {value:?}"))?;
            }
            _ => positional.push(PathBuf::from(arg)),
        }
    }
    let [scene_path, out_path] = positional.as_slice() else {
        return Err("expected <scene.bin> <out.png>".into());
    };
    let bytes = std::fs::read(scene_path).map_err(|e| format!("{}: {e}", scene_path.display()))?;
    let scene = parse_scene(&bytes).map_err(|e| format!("{}: {e}", scene_path.display()))?;
    render(&scene, view, size, mirror, out_path)
}

/// The reflected half (M3-T12): off by default.
#[derive(Clone, Copy, Default)]
struct Mirror {
    on: bool,
    unmirrored: u32,
}

fn parse_size(value: &str) -> Option<PhysicalSize> {
    let (w, h) = value.split_once('x')?;
    let size = PhysicalSize::new(w.parse().ok()?, h.parse().ok()?);
    (!size.is_empty()).then_some(size)
}

fn render(
    scene: &Scene,
    view: View,
    size: PhysicalSize,
    mirror: Mirror,
    out: &Path,
) -> Result<(), String> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let gpu = pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default()))
        .map_err(|e| e.to_string())?;
    let target = OffscreenTarget::new(&gpu, size);
    let mut renderer = WgpuRenderer::new(&gpu, target.format(), size);

    let vertex_count = u32::try_from(scene.positions.len()).map_err(|e| e.to_string())?;
    let index_count = u32::try_from(scene.indices.len()).map_err(|e| e.to_string())?;
    let body = BodyBuffers::create(&gpu.device, vertex_count, index_count);
    gpu.queue
        .write_buffer(&body.positions, 0, bytemuck::cast_slice(&scene.positions));
    gpu.queue
        .write_buffer(&body.normals, 0, bytemuck::cast_slice(&scene.normals));
    gpu.queue
        .write_buffer(&body.indices, 0, bytemuck::cast_slice(&scene.indices));
    renderer.set_body(Some(body));

    let line_count = u32::try_from(scene.lines.len()).map_err(|e| e.to_string())?;
    let instances = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("snapshot.lines"),
        size: u64::from(line_count.max(1)) * LINE_INSTANCE_SIZE,
        usage: LINE_BUFFER_USAGES,
        mapped_at_creation: false,
    });
    gpu.queue
        .write_buffer(&instances, 0, bytemuck::cast_slice(&scene.lines));
    renderer.set_lines(Some(LineBuffers {
        instances,
        count: line_count,
    }));

    if !scene.piece_indices.is_empty() {
        let mut pieces = PieceBuffers::create(
            &gpu.device,
            u32::try_from(scene.piece_positions.len()).map_err(|e| e.to_string())?,
            u32::try_from(scene.piece_indices.len()).map_err(|e| e.to_string())?,
        );
        let vec3a = |v: &[[f32; 4]]| -> Vec<glam::Vec3A> {
            v.iter()
                .map(|p| glam::Vec3A::new(p[0], p[1], p[2]))
                .collect()
        };
        pieces.write(
            &gpu.queue,
            &vec3a(&scene.piece_positions),
            &vec3a(&scene.piece_normals),
            &scene.piece_colors,
            &scene.piece_indices,
        );
        renderer.set_pieces(Some(pieces));
    }

    renderer.set_mirror(mirror.on);
    renderer.set_unmirrored_lines(mirror.unmirrored);

    let input = frame_scene(scene, view, size);
    let mut timers = GpuTimers::new(&gpu, 1);
    for _ in 0..TIMED_FRAMES {
        draw(&gpu, &mut renderer, &target, &mut timers, &input, false);
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
    }
    draw(&gpu, &mut renderer, &target, &mut timers, &input, true);
    let pixels = pollster::block_on(target.read_pixels(&gpu)).map_err(|e| e.to_string())?;
    write_png(out, size, &pixels).map_err(|e| format!("{}: {e}", out.display()))?;

    println!(
        "{}: {}x{}, {} samples, adapter {} ({:?})",
        out.display(),
        size.width,
        size.height,
        renderer.sample_count(),
        gpu.caps.adapter_name,
        gpu.caps.backend
    );
    match timers.latest() {
        [] => println!("gpu main: no timing (timestamps unavailable)"),
        passes => {
            for pass in passes {
                println!("gpu {}: {:.3} ms", pass.label, pass.gpu_ms);
            }
        }
    }
    Ok(())
}

fn draw(
    gpu: &Gpu,
    renderer: &mut WgpuRenderer,
    target: &OffscreenTarget,
    timers: &mut GpuTimers,
    input: &FrameInput,
    readback: bool,
) {
    timers.begin_frame();
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("snapshot"),
        });
    renderer.render(
        &mut FrameCx {
            encoder: &mut encoder,
            target: target.view(),
            timers,
        },
        input,
    );
    timers.resolve(&mut encoder);
    if readback {
        target.copy_to_readback(&mut encoder);
    }
    gpu.queue.submit([encoder.finish()]);
    timers.end_frame(gpu);
}

/// A camera that sees the whole bounding sphere of the scene from `view`.
fn frame_scene(scene: &Scene, view: View, size: PhysicalSize) -> FrameInput {
    let points = scene
        .positions
        .iter()
        .map(|p| Vec3::new(p[0], p[1], p[2]))
        .chain(
            scene
                .lines
                .iter()
                .flat_map(|l| [Vec3::from(l.a), Vec3::from(l.b)]),
        );
    let (min, max) = points.fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(p), hi.max(p)),
    );
    let (centre, radius) = if min.x <= max.x {
        ((min + max) * 0.5, ((max - min) * 0.5).length().max(1.0))
    } else {
        (Vec3::ZERO, 1000.0)
    };

    #[allow(clippy::cast_precision_loss)]
    let (width, height) = (size.width as f32, size.height as f32);
    let aspect = width / height;
    let fov_y = FOV_Y_DEG.to_radians();
    // The narrower of the two half-angles must hold the sphere.
    let half_x = ((fov_y * 0.5).tan() * aspect).atan();
    let half = (fov_y * 0.5).min(half_x);
    let distance = radius / half.sin() * 1.05;
    let eye = centre + view.eye_dir() * distance;
    let near = ((distance - radius) * 0.5).max(10.0);

    FrameInput {
        view: glam::camera::rh::view::look_at_mat4(eye, centre, Vec3::Y),
        proj: glam::camera::rh::proj::directx::perspective_infinite_reverse(fov_y, aspect, near),
        eye,
        viewport_px: [width, height],
        px_scale: 1.0,
        clear_color: BACKGROUND,
        light_dir: Vec3::new(0.35, 0.8, 0.5),
        ..FrameInput::default()
    }
}

fn write_png(path: &Path, size: PhysicalSize, pixels: &[u8]) -> std::io::Result<()> {
    let file = BufWriter::new(File::create(path)?);
    let mut encoder = png::Encoder::new(file, size.width, size.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut writer = encoder.write_header().map_err(std::io::Error::other)?;
    writer
        .write_image_data(pixels)
        .map_err(std::io::Error::other)?;
    writer.finish().map_err(std::io::Error::other)
}

// --- Scene file ---------------------------------------------------------------------

fn parse_scene(bytes: &[u8]) -> Result<Scene, String> {
    let (rest, header) = if let Some(rest) = bytes.strip_prefix(MAGIC_V1.as_slice()) {
        (rest, 12)
    } else if let Some(rest) = bytes.strip_prefix(MAGIC_V2.as_slice()) {
        (rest, 20)
    } else {
        return Err("not a MOUSCENE1 or MOUSCENE2 file".into());
    };
    let (counts, rest) = rest.split_at_checked(header).ok_or("truncated header")?;
    let count = |i: usize| {
        let mut b = [0; 4];
        b.copy_from_slice(&counts[i * 4..i * 4 + 4]);
        u32::from_le_bytes(b) as usize
    };
    let (vertices, indices, lines) = (count(0), count(1), count(2));
    let (piece_vertices, piece_indices) = if header == 20 {
        (count(3), count(4))
    } else {
        (0, 0)
    };
    let sizes = [
        vertices * 16,
        vertices * 16,
        indices * 4,
        lines * 32,
        piece_vertices * 16,
        piece_vertices * 16,
        piece_vertices * 4,
        piece_indices * 4,
    ];
    if rest.len() != sizes.iter().sum::<usize>() {
        return Err(format!(
            "expected {} bytes after the header, found {}",
            sizes.iter().sum::<usize>(),
            rest.len()
        ));
    }
    if indices % 3 != 0 || piece_indices % 3 != 0 {
        return Err("indices are not a whole number of triangles".into());
    }
    let mut rest = rest;
    let [
        positions,
        normals,
        index_bytes,
        line_bytes,
        piece_positions,
        piece_normals,
        piece_colors,
        piece_index_bytes,
    ] = sizes.map(|n| {
        let (head, tail) = rest.split_at(n);
        rest = tail;
        head
    });
    let u32s = |b: &[u8]| -> Vec<u32> {
        b.as_chunks::<4>()
            .0
            .iter()
            .map(|&c| u32::from_le_bytes(c))
            .collect()
    };
    let floats = |b: &[u8]| -> Vec<[f32; 4]> {
        b.as_chunks::<16>()
            .0
            .iter()
            .map(|c| bytemuck::pod_read_unaligned::<[f32; 4]>(c))
            .collect()
    };
    let scene = Scene {
        positions: floats(positions),
        normals: floats(normals),
        indices: u32s(index_bytes),
        lines: line_bytes
            .as_chunks::<32>()
            .0
            .iter()
            .map(|c| bytemuck::pod_read_unaligned::<LineInstance>(c))
            .collect(),
        piece_positions: floats(piece_positions),
        piece_normals: floats(piece_normals),
        piece_colors: piece_colors.as_chunks::<4>().0.to_vec(),
        piece_indices: u32s(piece_index_bytes),
    };
    if let Some(&bad) = scene.indices.iter().find(|&&i| i as usize >= vertices) {
        return Err(format!("index {bad} out of {vertices} vertices"));
    }
    if let Some(&bad) = scene
        .piece_indices
        .iter()
        .find(|&&i| i as usize >= piece_vertices)
    {
        return Err(format!(
            "piece index {bad} out of {piece_vertices} vertices"
        ));
    }
    Ok(scene)
}

fn write_scene(path: &Path, scene: &Scene) -> std::io::Result<()> {
    let count = |n: usize| u32::try_from(n).map_err(std::io::Error::other);
    let mut out = BufWriter::new(File::create(path)?);
    out.write_all(MAGIC_V2)?;
    for n in [
        scene.positions.len(),
        scene.indices.len(),
        scene.lines.len(),
        scene.piece_positions.len(),
        scene.piece_indices.len(),
    ] {
        out.write_all(&count(n)?.to_le_bytes())?;
    }
    out.write_all(bytemuck::cast_slice(&scene.positions))?;
    out.write_all(bytemuck::cast_slice(&scene.normals))?;
    out.write_all(bytemuck::cast_slice(&scene.indices))?;
    out.write_all(bytemuck::cast_slice(&scene.lines))?;
    out.write_all(bytemuck::cast_slice(&scene.piece_positions))?;
    out.write_all(bytemuck::cast_slice(&scene.piece_normals))?;
    out.write_all(bytemuck::cast_slice(&scene.piece_colors))?;
    out.write_all(bytemuck::cast_slice(&scene.piece_indices))?;
    out.flush()
}

// --- Demo scene ---------------------------------------------------------------------

const AROUND: u32 = 96;
const ROWS: u32 = 120;
const TORSO_MM: f32 = 600.0;
const INK: [u8; 4] = [30, 30, 36, 255];
const ACCENT: [u8; 4] = [230, 60, 20, 255];
const NODE_FILL: [u8; 4] = [255, 255, 255, 255];
const WAIST_ROW: u32 = 66;
/// Piece colours, straight alpha: an opaque one and a translucent one.
const PIECE_FRONT: [u8; 4] = [70, 130, 220, 255];
const PIECE_SIDE: [u8; 4] = [230, 170, 40, 150];

/// Torso surface: elliptic sections with a waist, the front (+Z) flatter than the sides.
fn torso_point(row: u32, column: u32) -> Vec3 {
    #[allow(clippy::cast_precision_loss)]
    torso_at(row as f32, column as f32)
}

/// [`torso_point`] at fractional grid coordinates: on the smooth surface, off the facets
/// by well under the line bias.
fn torso_at(row: f32, column: f32) -> Vec3 {
    #[allow(clippy::cast_precision_loss)]
    let (t, s) = (row / ROWS as f32, column / AROUND as f32);
    let y = t * TORSO_MM;
    let waist = 1.0 - 0.22 * (-((y - 330.0) / 110.0).powi(2)).exp();
    let chest = 1.0 + 0.08 * (-((y - 470.0) / 60.0).powi(2)).exp();
    let rx = 170.0 * waist * chest;
    let rz = 115.0 * waist * chest;
    // Angle 0 faces +Z (front), increasing towards +X (the body's left).
    let angle = s * TAU;
    Vec3::new(rx * angle.sin(), y, rz * angle.cos())
}

fn demo_scene() -> Scene {
    let mut scene = Scene::default();
    let mut points = Vec::new();

    // Torso grid, open at both ends (an open border, as the real body has).
    for row in 0..=ROWS {
        for column in 0..AROUND {
            points.push(torso_point(row, column));
        }
    }
    let grid = |row: u32, column: u32| row * AROUND + column % AROUND;
    for row in 0..ROWS {
        for column in 0..AROUND {
            let (a, b) = (grid(row, column), grid(row, column + 1));
            let (c, d) = (grid(row + 1, column + 1), grid(row + 1, column));
            // Counter-clockwise from outside: column grows towards +X when seen from +Z.
            scene.indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    // Head: a UV sphere above the torso, separate from it.
    let head_centre = Vec3::new(0.0, TORSO_MM + 160.0, 0.0);
    let base = u32::try_from(points.len()).unwrap_or(u32::MAX);
    let (rings, segments) = (32u32, 48u32);
    for ring in 0..=rings {
        #[allow(clippy::cast_precision_loss)]
        let polar = ring as f32 / rings as f32 * PI;
        for segment in 0..segments {
            #[allow(clippy::cast_precision_loss)]
            let azimuth = segment as f32 / segments as f32 * TAU;
            let dir = Vec3::new(
                polar.sin() * azimuth.sin(),
                polar.cos(),
                polar.sin() * azimuth.cos(),
            );
            points.push(head_centre + dir * Vec3::new(95.0, 120.0, 105.0));
        }
    }
    let sphere = |ring: u32, segment: u32| base + ring * segments + segment % segments;
    for ring in 0..rings {
        for segment in 0..segments {
            let (a, b) = (sphere(ring, segment), sphere(ring, segment + 1));
            let (c, d) = (sphere(ring + 1, segment + 1), sphere(ring + 1, segment));
            // Rings go downwards here: reverse to stay counter-clockwise from outside.
            scene.indices.extend_from_slice(&[a, c, b, a, d, c]);
        }
    }

    scene.normals = vertex_normals(&points, &scene.indices);
    scene.positions = points.iter().map(|p| p.extend(0.0).to_array()).collect();

    demo_pieces(&mut scene);

    // Lines along mesh edges, so every segment lies exactly on the surface.
    let segment = |a: Vec3, b: Vec3, width_px: f32, color: [u8; 4]| LineInstance {
        a: a.to_array(),
        width_px,
        b: b.to_array(),
        color,
    };
    let waist_row = WAIST_ROW;
    for column in 0..AROUND {
        scene.lines.push(segment(
            torso_point(waist_row, column),
            torso_point(waist_row, column + 1),
            2.5,
            INK,
        ));
    }
    // Centre front (column 0) and centre back (column AROUND / 2), from row 20 to row 110.
    for (column, color) in [(0, ACCENT), (AROUND / 2, INK)] {
        for row in 20..110 {
            scene.lines.push(segment(
                torso_point(row, column),
                torso_point(row + 1, column),
                2.0,
                color,
            ));
        }
    }
    // A curved line on the body's left front, crossing the waist ring off the grid.
    let side = |step: u8| {
        let t = f32::from(step) / 60.0;
        torso_at(30.0 + 60.0 * t, 14.0 + 6.0 * (t * PI).sin())
    };
    for step in 0..60 {
        scene
            .lines
            .push(segment(side(step), side(step + 1), 1.5, INK));
    }
    // Nodes: a dark rim and a white centre, where the lines meet and at their ends.
    for (row, column) in [
        (waist_row, 0),
        (waist_row, AROUND / 2),
        (20, 0),
        (110, 0),
        (20, AROUND / 2),
    ] {
        let p = torso_point(row, column);
        scene.lines.push(segment(p, p, 11.0, INK));
        scene.lines.push(segment(p, p, 7.0, NODE_FILL));
    }
    scene
}

/// Two pieces on the torso grid below the waist, sharing the body's vertices and normals:
/// the front panel (opaque) and the left side panel (translucent).
fn demo_pieces(scene: &mut Scene) {
    let grid = |row: u32, column: u32| row * AROUND + column % AROUND;
    for (columns, color) in [(0..10, PIECE_FRONT), (10..22, PIECE_SIDE)] {
        let first = u32::try_from(scene.piece_positions.len()).unwrap_or(u32::MAX);
        let width = columns.end - columns.start + 1;
        for row in 20..=WAIST_ROW {
            for column in columns.start..=columns.end {
                let i = grid(row, column) as usize;
                scene.piece_positions.push(scene.positions[i]);
                scene.piece_normals.push(scene.normals[i]);
                scene.piece_colors.push(color);
            }
        }
        for row in 0..WAIST_ROW - 20 {
            for column in 0..width - 1 {
                let at = |r: u32, c: u32| first + r * width + c;
                let (a, b) = (at(row, column), at(row, column + 1));
                let (c, d) = (at(row + 1, column + 1), at(row + 1, column));
                scene.piece_indices.extend_from_slice(&[a, b, c, a, c, d]);
            }
        }
    }
}

/// Area-weighted vertex normals.
fn vertex_normals(points: &[Vec3], indices: &[u32]) -> Vec<[f32; 4]> {
    let mut normals = vec![Vec3::ZERO; points.len()];
    for t in indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| i as usize);
        let n = (points[b] - points[a]).cross(points[c] - points[a]);
        for i in [a, b, c] {
            normals[i] += n;
        }
    }
    normals
        .iter()
        .map(|n| n.normalize_or_zero().extend(0.0).to_array())
        .collect()
}
