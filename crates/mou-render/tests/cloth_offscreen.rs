//! Renders a test cloth (a grid) over and behind a body offscreen through the `main` pass and
//! checks the pixels: coverage, face and back sides, depth against the body (M4-T08).
//!
//! The buffers are created here, as the simulation will create them (D66).
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`
//! is set.
#![cfg(not(target_arch = "wasm32"))]

use glam::{Vec3, Vec3A};
use mou_render::wgpu;
use mou_render::{
    BODY_DEPTH_UNDER_CLOTH_MM, BodyBuffers, CLOTH_TRIM_REACH_MM, CLOTH_ZIP_OPEN_MM,
    CLOTH_ZIP_REACH_MM, ClothBuffers, ClothMark, ClothMarks, ClothRest, ClothStyle,
    ClothTrimBuffer, ClothZipBuffer, FrameCx, FrameInput, Gpu, GpuError, GpuRequest, GpuTimers,
    OffscreenTarget, PhysicalSize, Renderer, TrimStyle, Weave, WgpuRenderer, ZipPart, ZipStyle,
};

const SIZE: u32 = 64;
const C: u32 = SIZE / 2;
const BACKGROUND: [f32; 4] = [0.02, 0.025, 0.03, 1.0];
/// Easy to tell apart from each other and from the grey body.
/// Without sheen nor gloss, which would lift every channel.
const RED_BLUE: ClothStyle = ClothStyle {
    face: [0.8, 0.05, 0.05, 1.0],
    back: [0.05, 0.05, 0.8, 1.0],
    sheen: 0.0,
    gloss: 0.0,
    ..ClothStyle::TELA
};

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

struct Image {
    pixels: Vec<u8>,
    width: u32,
}

impl Image {
    fn rgb(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Face,
    Back,
    Body,
    Background,
}

/// What a pixel shows, from the colours of [`RED_BLUE`], the grey body and the dark
/// background.
fn seen([r, g, b]: [u8; 3]) -> Seen {
    let (r, g, b) = (i32::from(r), i32::from(g), i32::from(b));
    if r > b + 60 && r > g + 60 {
        Seen::Face
    } else if b > r + 60 && b > g + 60 {
        Seen::Back
    } else if r.abs_diff(b) < 20 && r > 80 {
        Seen::Body
    } else if r < 60 && g < 60 && b < 60 {
        Seen::Background
    } else {
        panic!("unexpected colour {:?}", [r, g, b]);
    }
}

/// Camera on +Z looking at the origin (the front view of D15), 40° vertical field.
fn camera() -> FrameInput {
    let eye = Vec3::new(0.0, 0.0, 600.0);
    #[allow(clippy::cast_precision_loss)]
    let px = SIZE as f32;
    FrameInput {
        view: glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, Vec3::Y),
        proj: mou_math::perspective_reverse_z(40f32.to_radians(), 1.0, 10.0),
        eye,
        viewport_px: [px, px],
        clear_color: BACKGROUND,
        light_dir: Vec3::Z,
        ..FrameInput::default()
    }
}

/// A grid of `n × n` quads over `[x0, x0 + side] × [-side/2, side/2]` in the plane `z`.
/// The face side looks towards +Z (counter-clockwise from there, normals +Z), or towards
/// -Z with `turned`.
fn grid(gpu: &Gpu, n: u32, x0: f32, side: f32, z: f32, turned: bool) -> ClothBuffers {
    let mut positions = Vec::new();
    let mut rest = Vec::new();
    #[allow(clippy::cast_precision_loss)]
    let step = side / n as f32;
    for j in 0..=n {
        for i in 0..=n {
            #[allow(clippy::cast_precision_loss)]
            let (x, y) = (x0 + i as f32 * step, -side / 2.0 + j as f32 * step);
            // Inverse mass in the fourth float: must not be read as w.
            positions.push([x, y, z, 7.0]);
            rest.push(ClothRest {
                uv: [x, y],
                piece: 3,
                pad: 0,
            });
        }
    }
    let nz = if turned { -1.0 } else { 1.0 };
    let normals = vec![[0.0, 0.0, nz, 0.0]; positions.len()];
    let mut indices = Vec::new();
    let row = n + 1;
    for j in 0..n {
        for i in 0..n {
            let corner = j * row + i;
            let (right, far, up) = (corner + 1, corner + row + 1, corner + row);
            let quad = if turned {
                [corner, far, right, corner, up, far]
            } else {
                [corner, right, far, corner, far, up]
            };
            indices.extend(quad);
        }
    }
    ClothBuffers::upload(
        &gpu.device,
        &gpu.queue,
        &positions,
        &normals,
        &rest,
        &indices,
    )
}

/// A body square of side 800 mm at z = 0, facing +Z.
fn body(gpu: &Gpu) -> BodyBuffers {
    let positions = [
        (-400.0, -400.0),
        (400.0, -400.0),
        (400.0, 400.0),
        (-400.0, 400.0),
    ]
    .map(|(x, y)| Vec3A::new(x, y, 0.0));
    BodyBuffers::upload(
        &gpu.device,
        &gpu.queue,
        &positions,
        &[Vec3A::Z; 4],
        &[0, 1, 2, 0, 2, 3],
    )
}

fn render(gpu: &Gpu, renderer: &mut WgpuRenderer, target: &OffscreenTarget) -> Image {
    let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut timers = GpuTimers::inert();
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("test"),
        });
    renderer.render(
        &mut FrameCx {
            encoder: &mut encoder,
            target: target.view(),
            timers: &mut timers,
        },
        &camera(),
    );
    target.copy_to_readback(&mut encoder);
    gpu.queue.submit([encoder.finish()]);
    let error = pollster::block_on(scope.pop());
    assert!(error.is_none(), "validation error: {error:?}");
    Image {
        pixels: pollster::block_on(target.read_pixels(gpu)).expect("readback"),
        width: target.size().width,
    }
}

fn setup(gpu: &Gpu) -> (OffscreenTarget, WgpuRenderer) {
    let size = PhysicalSize::new(SIZE, SIZE);
    let target = OffscreenTarget::new(gpu, size);
    let mut renderer = WgpuRenderer::new(gpu, target.format(), size);
    renderer.set_body(Some(body(gpu)));
    renderer.set_cloth_style(RED_BLUE);
    (target, renderer)
}

#[test]
fn a_cloth_in_front_of_the_body_covers_its_pixels_only() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    // 200 mm square at z = 20: at 580 mm with a 40° field, about ±15 px around the centre.
    renderer.set_cloth(Some(grid(&gpu, 20, -100.0, 200.0, 20.0, false)));
    let image = render(&gpu, &mut renderer, &target);
    for (x, y) in [(C, C), (C - 10, C - 10), (C + 10, C + 10), (C - 10, C + 10)] {
        assert_eq!(
            seen(image.rgb(x, y)),
            Seen::Face,
            "({x}, {y}) inside the cloth"
        );
    }
    for (x, y) in [(C - 20, C), (C + 20, C), (C, C - 20), (C, C + 20), (2, 2)] {
        assert_eq!(
            seen(image.rgb(x, y)),
            Seen::Body,
            "({x}, {y}) outside the cloth"
        );
    }

    // `None` takes the garment away.
    renderer.set_cloth(None);
    let image = render(&gpu, &mut renderer, &target);
    assert_eq!(seen(image.rgb(C, C)), Seen::Body);
}

#[test]
fn face_and_back_sides_differ() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    renderer.set_cloth(Some(grid(&gpu, 4, -100.0, 200.0, 20.0, false)));
    let face = render(&gpu, &mut renderer, &target).rgb(C, C);
    renderer.set_cloth(Some(grid(&gpu, 4, -100.0, 200.0, 20.0, true)));
    let back = render(&gpu, &mut renderer, &target).rgb(C, C);
    assert_eq!(seen(face), Seen::Face, "{face:?}");
    assert_eq!(seen(back), Seen::Back, "{back:?}");
    // The back takes the light of the scene too, dimmed a little (M7, in place of the shade of
    // M4-T25): the same albedo on the other side is darker, and far from black.
    assert!(face[0] > back[2] + 8, "{face:?} vs {back:?}");
    assert!(face[0] < back[2] + 40, "{face:?} vs {back:?}");

    // The default calico: the back a darker tone of the face, still a light cloth.
    renderer.set_cloth_style(ClothStyle::default());
    assert_eq!(renderer.cloth_style(), ClothStyle::default());
    let luma = |c: [u8; 3]| c.iter().map(|&v| u32::from(v)).sum::<u32>();
    let back = render(&gpu, &mut renderer, &target).rgb(C, C);
    renderer.set_cloth(Some(grid(&gpu, 4, -100.0, 200.0, 20.0, false)));
    let face = render(&gpu, &mut renderer, &target).rgb(C, C);
    assert!(
        luma(face) > luma(back) + 30,
        "default face {face:?} and back {back:?} too close"
    );
    assert!(
        luma(back) * 10 > luma(face) * 7,
        "default back {back:?} reads as a hole beside {face:?}"
    );
}

/// The weave is drawn where a pixel can show it and is gone, not aliased, where its repeat is
/// under two pixels: from afar the cloth cannot flicker.
#[test]
fn a_weave_finer_than_the_pixels_fades_into_its_mean() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    renderer.set_cloth(Some(grid(&gpu, 4, -100.0, 200.0, 20.0, false)));
    let mut spread = |weave, thread_mm| {
        renderer.set_cloth_style(ClothStyle {
            weave,
            thread_mm,
            relief: 1.0,
            mottle: 0.0,
            yarn: [0.0; 4],
            ..RED_BLUE
        });
        let image = render(&gpu, &mut renderer, &target);
        let reds = (C - 6..C + 6).flat_map(|y| (C - 6..C + 6).map(move |x| (x, y)));
        let reds: Vec<u8> = reds.map(|(x, y)| image.rgb(x, y)[0]).collect();
        reds.iter().max().unwrap() - reds.iter().min().unwrap()
    };
    for weave in [
        Weave::Plain,
        Weave::Twill,
        Weave::Satin,
        Weave::Knit,
        Weave::Herringbone,
    ] {
        let coarse = spread(weave, 200.0);
        assert!(coarse > 20, "{weave:?} drawn: {coarse}");
        for thread_mm in [0.5, 1.3, 2.9] {
            let fine = spread(weave, thread_mm);
            assert!(fine <= 6, "{weave:?} at {thread_mm} mm: {fine}");
        }
    }
}

/// [`grid`] with a seam down its middle, at `x = shift`, and an edge folded along `y = 0`, from
/// which the cloth extends both ways.
fn trimmed(gpu: &Gpu, shift: f32, seam: bool, edge: bool) -> ClothBuffers {
    let mut cloth = grid(gpu, 20, shift - 100.0, 200.0, 20.0, false);
    let mut trim = Vec::new();
    for j in 0..=20_i16 {
        for i in 0..=20_i16 {
            let (x, y) = (f32::from(i) * 10.0 - 100.0, f32::from(j) * 10.0 - 100.0);
            let close = |on: bool, d: f32| {
                if on {
                    (CLOTH_TRIM_REACH_MM - d.abs()).max(0.0)
                } else {
                    0.0
                }
            };
            trim.push([
                [close(seam, x), 0.0, close(edge, y), 0.0],
                [y + 200.0, 0.0, x + 200.0, 0.0],
            ]);
        }
    }
    let mut buffer = ClothTrimBuffer::default();
    assert!(buffer.write(&gpu.device, &gpu.queue, &trim, &[], &[]));
    assert!(
        !buffer.write(&gpu.device, &gpu.queue, &trim, &[], &[]),
        "kept"
    );
    cloth.trim = buffer.buffers().expect("written").0.clone();
    cloth
}

/// A seam is a shade on its line and nothing a few centimetres away; thinner than a pixel it
/// only dims, and leaves no dashes; the stitches of a hem are at its depth.
#[test]
fn seams_and_hems_are_drawn_where_they_are() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    let mut draw = |trim: TrimStyle, seam, edge| {
        renderer.set_cloth_style(ClothStyle {
            relief: 0.0,
            mottle: 0.0,
            yarn: [0.0; 4],
            trim,
            ..RED_BLUE
        });
        renderer.set_cloth(Some(trimmed(&gpu, 0.0, seam, edge)));
        render(&gpu, &mut renderer, &target)
    };
    let plain = draw(TrimStyle::TELA, false, false);
    // A pixel is some 6.6 mm: a wide seam, then a thin one.
    let wide = TrimStyle {
        seam_mm: 8.0,
        seam_depth: 0.0,
        ..TrimStyle::TELA
    };
    let red = |image: &Image, x: u32, y: u32| i32::from(image.rgb(x, y)[0]);
    let seam = draw(wide, true, false);
    for y in C - 10..C + 10 {
        let on = red(&plain, C, y) - red(&seam, C, y);
        assert!(on > 15, "row {y}: {on}");
        assert_eq!(seam.rgb(C + 12, y), plain.rgb(C + 12, y), "row {y}");
    }
    let thin = draw(
        TrimStyle {
            seam_mm: 0.6,
            seam_depth: 0.0,
            ..TrimStyle::TELA
        },
        true,
        false,
    );
    let column: Vec<i32> = (C - 10..C + 10).map(|y| red(&thin, C, y)).collect();
    let (low, high) = (column.iter().min().unwrap(), column.iter().max().unwrap());
    assert!(high - low <= 3, "a thin seam is even: {column:?}");
    let dimmed = red(&plain, C, C) - high;
    assert!((1..15).contains(&dimmed), "and faint: {dimmed}");

    // Green thread, 40 mm deep.
    let hem = TrimStyle {
        hem_mm: 40.0,
        fold: 0.0,
        thread_mm: 6.0,
        thread: [0.0, 0.8, 0.0, 1.0],
        ..TrimStyle::TELA
    };
    let hem = draw(hem, false, true);
    let green = |y: u32| i32::from(hem.rgb(C, y)[1]);
    let brightest = (C + 2..C + 14).max_by_key(|&y| green(y)).unwrap();
    assert!((C + 5..=C + 7).contains(&brightest), "row {brightest}");
    assert!(green(brightest) > green(C + 12) + 40);
}

/// A garment seen from afar moves by less than a pixel: a seam thinner than a pixel keeps its
/// weight wherever it falls between the pixels, so it does not flicker.
#[test]
fn a_seam_thinner_than_a_pixel_does_not_flicker() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    renderer.set_cloth_style(ClothStyle {
        relief: 0.0,
        mottle: 0.0,
        yarn: [0.0; 4],
        trim: TrimStyle {
            seam_mm: 1.3,
            seam_shade: 1.0,
            ..TrimStyle::TELA
        },
        ..RED_BLUE
    });
    // Over a pixel, some 6.6 mm, by eighths.
    let weights: Vec<i32> = (0..8_u8)
        .map(|k| {
            let shift = f32::from(k) * 0.83;
            let mut row = |seam| {
                renderer.set_cloth(Some(trimmed(&gpu, shift, seam, false)));
                let image = render(&gpu, &mut renderer, &target);
                (C - 6..C + 8)
                    .map(|x| i32::from(image.rgb(x, C)[0]))
                    .sum::<i32>()
            };
            row(false) - row(true)
        })
        .collect();
    let (low, high) = (weights.iter().min().unwrap(), weights.iter().max().unwrap());
    assert!(*low > 30, "the seam is seen: {weights:?}");
    assert!(high * 10 <= low * 13, "and always as much: {weights:?}");
}

/// M4-b M4: the piece selected, or under the pointer, is tinted in the garment by the weight
/// of its mark, on both sides; another piece, or no mark, leaves the fabric as it is. The
/// uniform is written only when the marks change.
#[test]
fn a_marked_piece_is_tinted_in_the_garment() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    // The grid is all piece 3.
    renderer.set_cloth(Some(grid(&gpu, 4, -100.0, 200.0, 20.0, false)));
    let plain = render(&gpu, &mut renderer, &target).rgb(C, C);
    assert_eq!(seen(plain), Seen::Face);
    let green = |piece, weight| ClothMark {
        piece,
        color: [0.05, 0.8, 0.05],
        weight,
    };

    // Another piece selected: nothing changes.
    let other = ClothMarks {
        selected: Some(green(5, 1.0)),
        hovered: None,
    };
    assert!(renderer.set_cloth_marks(other));
    assert!(
        !renderer.set_cloth_marks(other),
        "the same marks write nothing"
    );
    assert_eq!(renderer.cloth_marks(), other);
    assert_eq!(render(&gpu, &mut renderer, &target).rgb(C, C), plain);

    // This piece selected: all the colour of the mark.
    assert!(renderer.set_cloth_marks(ClothMarks {
        selected: Some(green(3, 1.0)),
        hovered: None,
    }));
    let selected = render(&gpu, &mut renderer, &target).rgb(C, C);
    assert!(
        selected[1] > selected[0] + 60 && selected[1] > selected[2] + 60,
        "{selected:?}"
    );
    // Under the pointer at half the weight: between the two.
    assert!(renderer.set_cloth_marks(ClothMarks {
        selected: Some(green(5, 1.0)),
        hovered: Some(green(3, 0.5)),
    }));
    let hovered = render(&gpu, &mut renderer, &target).rgb(C, C);
    assert!(
        hovered[1] > plain[1] + 30 && hovered[1] + 30 < selected[1],
        "{plain:?} {hovered:?} {selected:?}"
    );
    assert!(hovered[0] + 30 < plain[0], "{plain:?} {hovered:?}");
    // The back side too.
    renderer.set_cloth(Some(grid(&gpu, 4, -100.0, 200.0, 20.0, true)));
    let back = render(&gpu, &mut renderer, &target).rgb(C, C);
    assert!(back[1] > back[0] + 10, "{back:?}");

    // No marks: the fabric again.
    renderer.set_cloth(Some(grid(&gpu, 4, -100.0, 200.0, 20.0, false)));
    assert!(renderer.set_cloth_marks(ClothMarks::default()));
    assert_eq!(render(&gpu, &mut renderer, &target).rgb(C, C), plain);
}

#[test]
fn a_cloth_behind_the_body_is_hidden() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    renderer.set_cloth(Some(grid(&gpu, 8, -100.0, 200.0, -20.0, false)));
    let image = render(&gpu, &mut renderer, &target);
    assert_eq!(seen(image.rgb(C, C)), Seen::Body);

    // Without the body it shows.
    renderer.set_body(None);
    let image = render(&gpu, &mut renderer, &target);
    assert_eq!(seen(image.rgb(C, C)), Seen::Face);
    assert_eq!(seen(image.rgb(2, 2)), Seen::Background);
}

/// The body under a garment is drawn `BODY_DEPTH_UNDER_CLOTH_MM` further from the eye
/// (M4-T25): skin a few millimetres through the fabric (a detail the field of the collision
/// does not see) is hidden, skin centimetres in front still hides the fabric.
#[test]
fn skin_a_few_millimetres_through_the_garment_is_hidden() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    let through = 0.5 * BODY_DEPTH_UNDER_CLOTH_MM;
    renderer.set_cloth(Some(grid(&gpu, 8, -100.0, 200.0, -through, false)));
    let image = render(&gpu, &mut renderer, &target);
    assert_eq!(seen(image.rgb(C, C)), Seen::Face);
    // The body beside the garment is still drawn.
    assert_eq!(seen(image.rgb(2, 2)), Seen::Body);
}

#[test]
fn the_mirror_does_not_reflect_the_cloth() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    // The right half only (x from 20 to 160 mm): its reflection would cover x < 0.
    renderer.set_cloth(Some(grid(&gpu, 8, 20.0, 140.0, 20.0, false)));
    renderer.set_mirror(true);
    let image = render(&gpu, &mut renderer, &target);
    assert_eq!(seen(image.rgb(C + 8, C)), Seen::Face);
    assert_eq!(seen(image.rgb(C - 8, C)), Seen::Body);
}

#[test]
#[should_panic(expected = "whole triangles")]
fn a_partial_triangle_is_refused() {
    let Some(gpu) = gpu_or_skip() else {
        panic!("whole triangles (skipped: no GPU)");
    };
    let (_target, mut renderer) = setup(&gpu);
    let mut cloth = ClothBuffers::create(&gpu.device, 4, 6);
    cloth.index_count = 4;
    renderer.set_cloth(Some(cloth));
}

/// [`grid`] with a zip down its middle from `top` (open) to `top - len` (sewn), its slider and
/// its stop if `parts`.
fn zipped(gpu: &Gpu, top: f32, len: f32, parts: bool) -> ClothBuffers {
    let mut cloth = grid(gpu, 20, -100.0, 200.0, 20.0, false);
    let mut zip = Vec::new();
    for j in 0..=20_i16 {
        for i in 0..=20_i16 {
            let (x, y) = (f32::from(i) * 10.0 - 100.0, f32::from(j) * 10.0 - 100.0);
            let side = if x < 0.0 { 1.0 } else { -1.0 };
            zip.push([
                (CLOTH_ZIP_REACH_MM - x.abs()).max(0.0),
                top - y + CLOTH_ZIP_OPEN_MM,
                len - (top - y),
                side,
            ]);
        }
    }
    // The vertices of the middle column, row `j` at y = 10 j - 100.
    let at = |j: u32| {
        [
            j * 21 + 10,
            (j - 1) * 21 + 10,
            j * 21 + 10,
            (j - 1) * 21 + 10,
        ]
    };
    let solids = [
        ZipPart {
            at: at(14),
            to: at(12),
            share: [0.0; 4],
            kind: 0,
            pad: [0; 3],
        },
        ZipPart {
            at: at(6),
            to: at(5),
            share: [0.0; 4],
            kind: 1,
            pad: [0; 3],
        },
    ];
    let mut buffer = ClothZipBuffer::default();
    assert!(buffer.zips().is_none());
    let count = if parts { 2 } else { 0 };
    buffer.write(
        &gpu.device,
        &gpu.queue,
        &zip,
        solids.into_iter().take(count),
    );
    cloth.zips = buffer.zips();
    cloth
}

/// The teeth are as wide as the style says, between the ends of the zip and nowhere else; with
/// a pitch finer than a pixel no row differs from the next; a zip that does not show has none.
#[test]
fn the_teeth_of_a_zip_are_where_it_is_and_do_not_flicker() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    let mut draw = |zip: ZipStyle, parts| {
        renderer.set_cloth_style(ClothStyle {
            relief: 0.0,
            mottle: 0.0,
            yarn: [0.0; 4],
            zip,
            ..RED_BLUE
        });
        renderer.set_cloth(Some(zipped(&gpu, 60.0, 100.0, parts)));
        render(&gpu, &mut renderer, &target)
    };
    let green = ZipStyle {
        half_mm: 14.0,
        pitch_mm: 2.0,
        metal: 0.0,
        stitch_mm: 0.0,
        teeth: [0.05, 0.8, 0.05],
        tape: [0.05, 0.4, 0.05],
        slider: [0.05, 0.05, 0.8],
        slider_size: 5.0,
    };
    let is_green = |[r, g, b]: [u8; 3]| g > r.saturating_add(40) && g > b.saturating_add(40);
    // A pixel is some 6.6 mm: the zip goes from row -9 to row +6 about the middle, and is 28 mm
    // wide, four pixels.
    for metal in [0.0, 1.0] {
        let image = draw(
            ZipStyle {
                metal,
                slider_size: 0.5,
                ..green
            },
            false,
        );
        let row = |y: u32| (0..SIZE).filter(|&x| is_green(image.rgb(x, y))).count();
        for y in C - 8..C + 5 {
            assert!(
                (3..=5).contains(&row(y)),
                "metal {metal}, row {y}: {}",
                row(y)
            );
            // Clear of the shade of the slider at the top.
            for x in [C - 1, C].into_iter().filter(|_| y >= C - 5) {
                let (a, b) = (image.rgb(x, y), image.rgb(x, C));
                for k in 0..3 {
                    assert!(a[k].abs_diff(b[k]) <= 6, "row {y}: {a:?}, {b:?}");
                }
            }
        }
        for y in C + 8..C + 14 {
            assert_eq!(row(y), 0, "metal {metal}: teeth below the stop, row {y}");
        }
    }
    let hidden = draw(
        ZipStyle {
            half_mm: 0.0,
            ..green
        },
        false,
    );
    for y in 0..SIZE {
        assert!((0..SIZE).all(|x| !is_green(hidden.rgb(x, y))), "row {y}");
    }
    // The slider, some 40 mm wide here, over the teeth at y = 40 and its pull under it; the stop
    // at y = -40.
    let image = draw(green, true);
    for (y, what) in [(C - 5, "slider"), (C + 6, "stop")] {
        assert_eq!(seen(image.rgb(C, y)), Seen::Back, "the {what} is blue");
    }
}
