//! Renders an empty scene offscreen and checks that the `main` pass clears to the background,
//! after sRGB encoding and the multisample resolve.
//!
//! Without a GPU adapter the test prints a warning and passes, unless
//! `MOU_REQUIRE_GPU=1` is set.
#![cfg(not(target_arch = "wasm32"))]

use mou_render::wgpu;
use mou_render::{
    BACKGROUND_COLOR_LINEAR, ClothBuffers, FrameCx, FrameInput, Gpu, GpuError, GpuRequest,
    GpuTimers, OffscreenTarget, PhysicalSize, Renderer, WgpuRenderer,
};

const SIZE: u32 = 64;
const TOLERANCE: u8 = 2;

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

fn linear_to_srgb8(c: f32) -> u8 {
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    // Value is clamped to 0..=255 first, so the cast cannot truncate.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let v = (s.clamp(0.0, 1.0) * 255.0).round() as u8;
    v
}

fn expected(linear: [f32; 4]) -> [u8; 4] {
    let [r, g, b, a] = linear;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let a = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
    [
        linear_to_srgb8(r),
        linear_to_srgb8(g),
        linear_to_srgb8(b),
        a,
    ]
}

fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
    let i = ((y * SIZE + x) * 4) as usize;
    [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
}

fn assert_close(actual: [u8; 4], expected: [u8; 4], what: &str) {
    let ok = actual
        .iter()
        .zip(expected)
        .all(|(a, e)| a.abs_diff(e) <= TOLERANCE);
    assert!(
        ok,
        "{what}: got {actual:?}, expected {expected:?} ±{TOLERANCE}"
    );
}

fn render_and_read(
    gpu: &Gpu,
    renderer: &mut WgpuRenderer,
    target: &OffscreenTarget,
    input: &FrameInput,
) -> Vec<u8> {
    let mut timers = GpuTimers::new(gpu, 1);
    timers.begin_frame();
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
        input,
    );
    timers.resolve(&mut encoder);
    target.copy_to_readback(&mut encoder);
    gpu.queue.submit([encoder.finish()]);
    timers.end_frame(gpu);
    pollster::block_on(target.read_pixels(gpu)).expect("readback")
}

#[test]
fn an_empty_scene_is_the_background() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    eprintln!(
        "adapter: {} ({:?})",
        gpu.caps.adapter_name, gpu.caps.backend
    );
    let size = PhysicalSize::new(SIZE, SIZE);
    let target = OffscreenTarget::new(&gpu, size);
    let mut renderer = WgpuRenderer::new(&gpu, target.format(), size);

    let background = expected(BACKGROUND_COLOR_LINEAR);
    let pixels = render_and_read(&gpu, &mut renderer, &target, &FrameInput::default());
    assert_eq!(pixels.len(), (SIZE * SIZE * 4) as usize);
    for (x, y) in [(0, 0), (SIZE / 2, SIZE / 2), (SIZE - 1, SIZE - 1)] {
        assert_close(pixel(&pixels, x, y), background, "background");
    }

    // The clear colour comes from the frame input.
    let red = [0.5, 0.0, 0.0, 1.0];
    let input = FrameInput {
        clear_color: red,
        ..FrameInput::default()
    };
    let pixels = render_and_read(&gpu, &mut renderer, &target, &input);
    assert_close(pixel(&pixels, SIZE / 2, SIZE / 2), expected(red), "red");
}

#[test]
fn an_empty_cloth_is_kept_but_draws_nothing() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    // Created outside the renderer, as the simulation will do (D66), still without triangles.
    let cloth = ClothBuffers::create(&gpu.device, 3, 3);
    let size = PhysicalSize::new(SIZE, SIZE);
    let target = OffscreenTarget::new(&gpu, size);
    let mut renderer = WgpuRenderer::new(&gpu, target.format(), size);
    renderer.set_cloth(Some(cloth.clone()));
    let kept = renderer.cloth().expect("kept");
    assert_eq!((&kept.positions, kept.index_count), (&cloth.positions, 0));

    let pixels = render_and_read(&gpu, &mut renderer, &target, &FrameInput::default());
    assert_close(
        pixel(&pixels, SIZE / 2, SIZE / 2),
        expected(BACKGROUND_COLOR_LINEAR),
        "nothing drawn from a cloth without triangles",
    );
}
