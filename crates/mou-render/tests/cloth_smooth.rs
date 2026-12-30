//! The garment drawn rounder than its triangles (`cloth_smooth.wgsl`, D204), on a sheet bent
//! round a cylinder, whose profile is known: where the drawn profile is, with and without, and
//! that nothing opens between the patches. Then what lies on it (`buttons.wgsl`): a buttonhole and
//! the edge of a lap over a fold are seen whole. Then off the skin (D210): a sheet under it is
//! drawn over it, whole, and one clear of it as it was.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(not(target_arch = "wasm32"))]
#![allow(clippy::cast_precision_loss)]

use glam::{Vec2, Vec3};
use mou_render::wgpu;
use mou_render::{
    CLOTH_AROUND_NONE, CLOTH_LIFT_MM, ClothAround, ClothBuffers, ClothButton, ClothButtonBuffer,
    ClothMark, ClothMarks, ClothRest, ClothSkin, ClothStyle, ClothTrimBuffer, FrameCx, FrameInput,
    Gpu, GpuError, GpuRequest, GpuTimers, OffscreenTarget, PhysicalSize, Renderer, RibbonVertex,
    WgpuRenderer,
};

const SIZE: u32 = 1000;
/// Width and height of what is seen at the axis of the cylinder, mm.
const VIEW_MM: f32 = 250.0;
const BACKGROUND: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
/// The lattice of the simulation and the radius of a tight fold.
const STEP: f32 = 15.0;
const RADIUS: f32 = 50.0;
/// Nodes to a side.
const N: u32 = 21;
/// A pixel with less blue than this leaves is all cloth: one of its four samples on the background
/// would be a quarter.
const ALL: f32 = 0.85;
/// The piece the ribbons say they are of, to be told from the cloth.
const MARKED: u32 = 7;
/// How much the nodes of the two colours of the chessboard stand off, mm, one out and one in.
const RIPPLE: f32 = 0.5;

fn gpu_or_skip() -> Option<Gpu> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    match pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default())) {
        Ok(gpu) => Some(gpu),
        Err(GpuError::NoAdapter) if std::env::var("MOU_REQUIRE_GPU").as_deref() != Ok("1") => {
            eprintln!("warning: no GPU adapter, skipping (set MOU_REQUIRE_GPU=1 to fail)");
            None
        }
        Err(e) => panic!("GPU required but unavailable: {e}"),
    }
}

/// A square sheet cut like a chessboard, its threads turned by `turn` to the vertical axis it is
/// bent round at `radius` (below 0 a valley, seen from inside), with a ripple of the lattice of `ripple` on it.
fn sheet(gpu: &Gpu, turn: f32, radius: f32, ripple: f32) -> ClothBuffers {
    let middle = (N - 1) as f32 / 2.0;
    let (mut positions, mut normals, mut rest) = (Vec::new(), Vec::new(), Vec::new());
    let mut around: Vec<ClothAround> = Vec::new();
    for (j, i) in (0..N).flat_map(|j| (0..N).map(move |i| (j, i))) {
        let uv = Vec2::new(i as f32 - middle, j as f32 - middle) * STEP;
        let on = Vec2::from_angle(turn).rotate(uv);
        let (sin, cos) = (on.x / radius).sin_cos();
        let out = if (i + j) % 2 == 0 { ripple } else { -ripple };
        let r = radius + out;
        positions.push([r * sin, on.y, r * cos, 1.0]);
        normals.push([sin, 0.0, cos, 0.0]);
        rest.push(ClothRest {
            uv: uv.to_array(),
            piece: 0,
            pad: 0,
        });
        let v = j * N + i;
        around.push(if [i, j].iter().any(|&k| k == 0 || k == N - 1) {
            [CLOTH_AROUND_NONE, 1, 0, 0, 0, 0, 0, 0]
        } else {
            let (up, down) = (v + N, v - N);
            [v + 1, v - 1, up, down, up + 1, down + 1, up - 1, down - 1]
        });
    }
    let mut indices = Vec::new();
    for (j, i) in (0..N - 1).flat_map(|j| (0..N - 1).map(move |i| (j, i))) {
        let a = j * N + i;
        let [b, c, d] = [a + 1, a + N + 1, a + N];
        indices.extend(if (i + j) % 2 == 0 {
            [a, b, c, a, c, d]
        } else {
            [a, b, d, b, c, d]
        });
    }
    let (device, queue) = (&gpu.device, &gpu.queue);
    let mut cloth = ClothBuffers::upload(device, queue, &positions, &normals, &rest, &indices);
    let mut buffer = ClothTrimBuffer::default();
    let trim = vec![[[0.0; 4]; 2]; positions.len()];
    buffer.write(device, queue, &trim, &around, &[]);
    cloth.around = buffer.around().cloned();
    cloth
}

/// `cloth` seen square from the front, parallel, the vertices of piece [`MARKED`] in green: sRGB.
fn picture(gpu: &Gpu, cloth: ClothBuffers) -> Vec<u8> {
    let size = PhysicalSize::new(SIZE, SIZE);
    let target = OffscreenTarget::new(gpu, size);
    let mut renderer = WgpuRenderer::new(gpu, target.format(), size);
    renderer.set_cloth_style(ClothStyle {
        face: [1.0, 0.0, 0.0, 1.0],
        back: [1.0, 0.0, 0.0, 1.0],
        sheen: 0.0,
        gloss: 0.0,
        ..ClothStyle::TELA
    });
    renderer.set_cloth_marks(ClothMarks {
        selected: Some(ClothMark {
            piece: MARKED,
            color: [0.0, 1.0, 0.0],
            weight: 1.0,
        }),
        hovered: None,
    });
    renderer.set_cloth(Some(cloth));
    // From so far that the rays are parallel to a hundredth of a pixel over the sheet.
    let eye = Vec3::new(0.0, 0.0, 1.0e5);
    let input = FrameInput {
        view: glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, Vec3::Y),
        proj: mou_math::perspective_reverse_z(2.0 * (0.5 * VIEW_MM / eye.z).atan(), 1.0, 10.0),
        eye,
        viewport_px: [SIZE as f32; 2],
        clear_color: BACKGROUND,
        ..FrameInput::default()
    };
    let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.render(
        &mut FrameCx {
            encoder: &mut encoder,
            target: target.view(),
            timers: &mut GpuTimers::inert(),
        },
        &input,
    );
    target.copy_to_readback(&mut encoder);
    gpu.queue.submit([encoder.finish()]);
    assert!(pollster::block_on(scope.pop()).is_none(), "validation");
    pollster::block_on(target.read_pixels(gpu)).expect("readback")
}

/// `cloth` as [`picture`] has it: 1 where it is, 0 on the background, per pixel.
fn covered(gpu: &Gpu, cloth: ClothBuffers) -> Vec<f32> {
    let pixels = picture(gpu, cloth);
    // The background is blue and the cloth has little: what its rim reflects. The target is
    // sRGB, the samples are averaged before.
    let linear = |c: u8| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let whole = |share: f32| if share > ALL { 1.0 } else { share };
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| whole(1.0 - linear(px[2])))
        .collect()
}

/// The largest distance of the profile to the right from the line `radius` from the axis, mm,
/// over the middle half of the picture.
fn off_the_cylinder(covered: &[f32], radius: f32) -> f32 {
    let mm = VIEW_MM / SIZE as f32;
    let size = SIZE as usize;
    (size / 4..3 * size / 4)
        .map(|row| {
            let right = &covered[row * size + size / 2..(row + 1) * size];
            let end = right.iter().sum::<f32>() * mm;
            (end - radius).abs()
        })
        .fold(0.0, f32::max)
}

/// The profile of a cylinder is a straight line; the lattice draws it as a chain of chords with
/// the ripple of its two colours, and the patches give the line back.
#[test]
fn a_sheet_round_a_cylinder_has_a_straight_profile() {
    let Some(gpu) = gpu_or_skip() else { return };
    for turn in [0.0_f32, 12.0, 27.0, 45.0] {
        let cloth = sheet(&gpu, turn.to_radians(), RADIUS, RIPPLE);
        let flat = ClothBuffers {
            around: None,
            ..cloth.clone()
        };
        let [flat, smooth] = [flat, cloth].map(|c| off_the_cylinder(&covered(&gpu, c), RADIUS));
        println!("{turn}°: {flat:.2} mm off as the triangles are, {smooth:.2} as patches");
        // With the diagonals along the axis (45°) the profile runs along one of them, whose nodes
        // are all of one colour: straight already. It is the side seam of a skirt, on the bias.
        assert!(
            turn > 40.0 || flat > 0.45,
            "{turn}°: nothing to cure, {flat}"
        );
        assert!(smooth < 0.2, "{turn}°: {smooth} mm");
    }
}

/// Two patches on a side have the same points on it to the bit: the background, seen through a
/// sheet with nothing behind, never shows inside the profile.
#[test]
fn nothing_opens_between_the_patches() {
    let Some(gpu) = gpu_or_skip() else { return };
    for turn in [0.0_f32, 12.0, 45.0] {
        let covered = covered(&gpu, sheet(&gpu, turn.to_radians(), RADIUS, RIPPLE));
        let (size, mm) = (SIZE as usize, VIEW_MM / SIZE as f32);
        for row in size / 4..3 * size / 4 {
            for col in 0..size {
                let x = (col as f32 + 0.5) * mm - 0.5 * VIEW_MM;
                if x.abs() < RADIUS - 2.0 {
                    let here = covered[row * size + col];
                    assert!(here > ALL, "{turn}°: a hole at ({col}, {row}), {here}");
                }
            }
        }
    }
}

/// The distance field of a cylinder of `radius` round the axis of the sheet, on the nodes the
/// solver has it (6 mm).
fn skin(gpu: &Gpu, radius: f32) -> ClothSkin {
    const NODE_MM: f32 = 6.0;
    const NODES: [u32; 3] = [31, 55, 31];
    let origin = NODES.map(|n| -0.5 * NODE_MM * (n - 1) as f32);
    let at = |k: u32, axis: usize| origin[axis] + NODE_MM * k as f32;
    let nodes: Vec<f32> = (0..NODES[2])
        .flat_map(|k| (0..NODES[1]).flat_map(move |_| (0..NODES[0]).map(move |i| (i, k))))
        .map(|(i, k)| at(i, 0).hypot(at(k, 2)) - radius)
        .collect();
    let (device, queue) = (&gpu.device, &gpu.queue);
    let field = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test.field"),
        size: 32,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let [x, y, z] = origin.map(f32::to_bits);
    let place = [x, y, z, NODE_MM.recip().to_bits()];
    let [nx, ny, nz] = NODES;
    let block = [place, [nx, ny, nz, 0]];
    queue.write_buffer(&field, 0, bytemuck::cast_slice(&block));
    let size = wgpu::Extent3d {
        width: nx,
        height: ny,
        depth_or_array_layers: nz,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test.field"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        // The solver has half floats; the shader reads either.
        format: wgpu::TextureFormat::R32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let layout = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(4 * nx),
        rows_per_image: Some(ny),
    };
    let bytes = bytemuck::cast_slice(&nodes);
    queue.write_texture(texture.as_image_copy(), bytes, layout, size);
    ClothSkin {
        field,
        texture: texture.create_view(&wgpu::TextureViewDescriptor::default()),
    }
}

/// A sheet 1 mm under the skin is drawn [`CLOTH_LIFT_MM`] over it, without a hole; one that is
/// clear of the skin is drawn as with none, to the byte.
#[test]
fn a_sheet_under_the_skin_is_drawn_over_it() {
    let Some(gpu) = gpu_or_skip() else { return };
    let on = |skin: Option<ClothSkin>, turn: f32| ClothBuffers {
        skin,
        ..sheet(&gpu, turn.to_radians(), RADIUS, 0.0)
    };
    for turn in [0.0, 27.0] {
        let under = RADIUS + 1.0;
        let drawn = covered(&gpu, on(Some(skin(&gpu, under)), turn));
        let off = off_the_cylinder(&drawn, under + CLOTH_LIFT_MM);
        println!("{turn}°: {off:.2} mm from {CLOTH_LIFT_MM} mm over the skin");
        assert!(off < 0.25, "{turn}°: {off} mm");
        let (size, mm) = (SIZE as usize, VIEW_MM / SIZE as f32);
        for row in size / 4..3 * size / 4 {
            for col in 0..size {
                let x = (col as f32 + 0.5) * mm - 0.5 * VIEW_MM;
                let here = drawn[row * size + col];
                assert!(
                    x.abs() > RADIUS || here > ALL,
                    "{turn}°: a hole at ({col}, {row}), {here}"
                );
            }
        }
        let clear = skin(&gpu, RADIUS - CLOTH_LIFT_MM - 0.5);
        let [clear, none] = [Some(clear), None].map(|skin| picture(&gpu, on(skin, turn)));
        assert!(clear == none, "{turn}°: a sheet clear of the skin moved");
    }
}

/// Where the sheet has the point `uv` of its flat piece, by the triangle `sheet` puts there.
#[allow(clippy::many_single_char_names)] // the corners of a cell, as in `sheet`
fn on_sheet(uv: Vec2) -> ([u32; 3], [f32; 3]) {
    let at = uv / STEP + Vec2::splat((N - 1) as f32 / 2.0);
    let cell = at.floor();
    let (x, y) = (at.x - cell.x, at.y - cell.y);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // well inside the sheet
    let (i, j) = (cell.x as u32, cell.y as u32);
    let a = j * N + i;
    let [b, c, d] = [a + 1, a + N + 1, a + N];
    match ((i + j) % 2 == 0, x > y, x + y < 1.0) {
        (true, true, _) => ([a, b, c], [1.0 - x, x - y, y]),
        (true, false, _) => ([a, c, d], [1.0 - y, x, y - x]),
        (false, _, true) => ([a, b, d], [1.0 - x - y, x, y]),
        (false, _, false) => ([b, c, d], [1.0 - y, x + y - 1.0, 1.0 - x]),
    }
}

/// A ribbon as `scene::worn_buttons` weaves it: lines across it every few mm, each with the same
/// rows.
struct Ribbon {
    name: &'static str,
    /// Per row, how far across and how high it stands, mm.
    rows: &'static [[f32; 2]],
    /// From its first line to the last, and how many steps.
    length: f32,
    steps: u16,
    half_mm: f32,
}

const RIBBONS: [Ribbon; 2] = [
    Ribbon {
        name: "hole",
        rows: &[[-2.5, 0.25], [0.0, 0.25], [2.5, 0.25]],
        length: 24.0,
        steps: 8,
        half_mm: 9.5,
    },
    // `EDGE_ROWS`.
    Ribbon {
        name: "lap",
        rows: &[
            [0.0, 0.0],
            [0.0, 0.8],
            [2.5, 0.8],
            [5.5, 0.6],
            [8.5, 0.35],
            [12.0, 0.1],
        ],
        length: 60.0,
        steps: 12,
        half_mm: 0.0,
    },
];

/// `ribbon` on the sheet, its first row through `from`, along `way` on the flat piece.
fn lay(gpu: &Gpu, cloth: &mut ClothBuffers, ribbon: &Ribbon, from: Vec2, way: Vec2) {
    let rows = u32::try_from(ribbon.rows.len()).expect("a few");
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for line in 0..=ribbon.steps {
        let along = ribbon.length * f32::from(line) / f32::from(ribbon.steps);
        for &[across, lift_mm] in ribbon.rows {
            let uv = from + way * along + way.perp() * across;
            let (at, share) = on_sheet(uv);
            vertices.push(RibbonVertex {
                at,
                piece: MARKED,
                share,
                lift_mm,
                rest: uv.to_array(),
                on: if ribbon.half_mm > 0.0 {
                    [along - 0.5 * ribbon.length, across]
                } else {
                    [across, along + 1.0]
                },
                half_mm: ribbon.half_mm,
                ..RibbonVertex::default()
            });
        }
    }
    for line in 0..u32::from(ribbon.steps) {
        for row in 0..rows - 1 {
            let a = line * rows + row;
            let [b, c, d] = [a + 1, a + rows, a + rows + 1];
            indices.extend([a, b, d, a, d, c]);
        }
    }
    // Without a button nothing is drawn: one of no size.
    let button = ClothButton {
        share: [0.25; 4],
        ..ClothButton::default()
    };
    let mut buffer = ClothButtonBuffer::default();
    buffer.write(
        &gpu.device,
        &gpu.queue,
        [button].into_iter(),
        vertices.into_iter(),
        &indices,
    );
    cloth.buttons = buffer.buttons();
}

/// How much of `ribbon` is seen, laid along the middle of a fold of `radius`, its threads turned by
/// `turn`: of the pixels half a millimetre or more inside its outline, those it colours.
fn seen(gpu: &Gpu, ribbon: &Ribbon, turn: f32, radius: f32, smooth: bool) -> f32 {
    let mut cloth = sheet(gpu, turn, radius, 0.0);
    let wide = ribbon.rows.iter().map(|r| r[0]);
    let (low, high) = (
        wide.clone().fold(f32::MAX, f32::min),
        wide.fold(f32::MIN, f32::max),
    );
    // The middle of the ribbon on the axis, a little off a node.
    let way = Vec2::X;
    let from =
        Vec2::new(4.0, 3.0) - way * (0.5 * ribbon.length) - way.perp() * (f32::midpoint(low, high));
    lay(gpu, &mut cloth, ribbon, from, way);
    if !smooth {
        cloth.around = None;
    }
    let pixels = picture(gpu, cloth);
    let (mut inside, mut shown) = (0.0_f32, 0.0_f32);
    let mm = VIEW_MM / SIZE as f32;
    for (k, px) in (0_u32..).zip(pixels.as_chunks::<4>().0) {
        let x = ((k % SIZE) as f32 + 0.5) * mm - 0.5 * VIEW_MM;
        let y = 0.5 * VIEW_MM - ((k / SIZE) as f32 + 0.5) * mm;
        if x.abs() >= radius.abs() {
            continue;
        }
        let flat = Vec2::new(radius * (x / radius).asin(), y);
        let own = Vec2::from_angle(-turn).rotate(flat) - from;
        let (along, across) = (own.dot(way), own.dot(way.perp()));
        let margin = 0.5;
        if along > margin
            && along < ribbon.length - margin
            && across > low + margin
            && across < high - margin
        {
            inside += 1.0;
            shown += f32::from(u8::from(px[1] > px[0]));
        }
    }
    assert!(inside > 1000.0, "{inside} pixels");
    shown / inside
}

/// A buttonhole and the edge of a lap lie on the cloth as it is drawn, not on the triangles of the
/// solver, which it leaves by up to half a millimetre on a fold: they are seen whole on it, however
/// the fold crosses them. On a garment drawn as its triangles are they are too.
#[test]
fn what_lies_on_the_cloth_does_not_sink_into_a_fold() {
    let Some(gpu) = gpu_or_skip() else { return };
    let mut sunk = Vec::new();
    for ribbon in &RIBBONS {
        for radius in [50.0, 100.0, -100.0] {
            for turn in [0.0_f32, 27.0, 90.0] {
                for smooth in [true, false] {
                    let share = seen(&gpu, ribbon, turn.to_radians(), radius, smooth);
                    let what = format!(
                        "{} at {turn}°, {radius} mm, smooth {smooth}: {:.1}% seen",
                        ribbon.name,
                        100.0 * share
                    );
                    println!("{what}");
                    // The last row of the lap is a tenth of a millimetre up: over the edge of a
                    // triangle as it is, a strip 5 mm long may just touch it.
                    if share < 0.99 {
                        sunk.push(what);
                    }
                }
            }
        }
    }
    assert!(sunk.is_empty(), "{sunk:#?}");
}
