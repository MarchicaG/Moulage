//! Offscreen frames through `FrameTarget` with GPU pass timers.
//!
//! Without a GPU adapter the test prints a warning and passes, unless
//! `MOU_REQUIRE_GPU=1` is set.
#![cfg(not(target_arch = "wasm32"))]

use mou_render::wgpu;
use mou_render::{
    FrameCx, FrameInput, FrameTarget, Gpu, GpuError, GpuRequest, GpuTimers, OFFSCREEN_FORMAT,
    OffscreenTarget, PhysicalSize, Renderer, WgpuRenderer,
};

const FRAMES: usize = 10;

fn gpu_or_skip(req: &GpuRequest) -> Option<Gpu> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    match pollster::block_on(Gpu::request(&instance, None, req)) {
        Ok(gpu) => Some(gpu),
        Err(GpuError::NoAdapter) if std::env::var("MOU_REQUIRE_GPU").as_deref() != Ok("1") => {
            eprintln!("warning: no GPU adapter, skipping (set MOU_REQUIRE_GPU=1 to fail)");
            None
        }
        Err(e) => panic!("GPU required but unavailable: {e}"),
    }
}

struct Scene {
    target: FrameTarget,
    renderer: WgpuRenderer,
}

impl Scene {
    fn new(gpu: &Gpu) -> Self {
        let size = PhysicalSize::new(64, 64);
        let target = FrameTarget::Offscreen(OffscreenTarget::new(gpu, size));
        // Nothing to draw: the main pass still clears and is timed.
        let renderer = WgpuRenderer::new(gpu, target.format(), size);
        Self { target, renderer }
    }

    /// One frame of the loop as the core will run it.
    fn frame(&mut self, gpu: &Gpu, timers: &mut GpuTimers) {
        timers.begin_frame();
        let frame = self.target.acquire(gpu).expect("offscreen never skips");
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("test.frame"),
            });
        self.renderer.render(
            &mut FrameCx {
                encoder: &mut encoder,
                target: frame.view(),
                timers,
            },
            &FrameInput::default(),
        );
        timers.resolve(&mut encoder);
        gpu.queue.submit([encoder.finish()]);
        self.target.present(gpu, frame);
        timers.end_frame(gpu);
    }
}

fn wait_idle(gpu: &Gpu) {
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
}

#[test]
fn main_pass_is_timed_when_timestamps_are_available() {
    let Some(gpu) = gpu_or_skip(&GpuRequest::default()) else {
        return;
    };
    eprintln!(
        "adapter: {} ({:?}), TIMESTAMP_QUERY: {}",
        gpu.caps.adapter_name, gpu.caps.backend, gpu.caps.timestamp_query
    );
    let mut scene = Scene::new(&gpu);
    assert_eq!(scene.target.format(), OFFSCREEN_FORMAT);
    let mut timers = GpuTimers::new(&gpu, 4);
    assert_eq!(timers.is_enabled(), gpu.caps.timestamp_query);

    // Back to back, faster than readings come back: busy buffers must be skipped,
    // never reused (a reuse would be a wgpu validation error, i.e. a panic).
    for _ in 0..FRAMES {
        scene.frame(&gpu, &mut timers);
    }
    // Paced: the GPU finishes between frames, as with vsync.
    for _ in 0..FRAMES {
        scene.frame(&gpu, &mut timers);
        wait_idle(&gpu);
    }

    if !gpu.caps.timestamp_query {
        assert_eq!(timers.latest(), []);
        return;
    }
    let main = timers
        .latest()
        .iter()
        .find(|t| t.label == "main")
        .expect("a reading for the main pass");
    eprintln!(
        "main pass: {:.4} ms, discarded readings: {}",
        main.gpu_ms,
        timers.discarded()
    );
    assert!(
        main.gpu_ms > 0.0 && main.gpu_ms < 100.0,
        "main pass time out of range: {} ms",
        main.gpu_ms
    );
    assert_eq!(timers.latest().len(), 1, "only the main pass is timed");
}

#[test]
fn timers_without_timestamp_feature_are_inert() {
    let req = GpuRequest {
        optional: wgpu::Features::empty(),
        ..GpuRequest::default()
    };
    let Some(gpu) = gpu_or_skip(&req) else {
        return;
    };
    assert!(!gpu.caps.timestamp_query);
    let mut scene = Scene::new(&gpu);
    let mut timers = GpuTimers::new(&gpu, 4);
    assert!(!timers.is_enabled());
    for _ in 0..FRAMES {
        scene.frame(&gpu, &mut timers);
        wait_idle(&gpu);
    }
    assert_eq!(timers.latest(), []);
    assert!(timers.render_pass("main").is_none());
    assert!(timers.compute_pass("sim").is_none());
}

#[test]
fn pass_budget_is_bounded() {
    let Some(gpu) = gpu_or_skip(&GpuRequest::default()) else {
        return;
    };
    if !gpu.caps.timestamp_query {
        eprintln!("no TIMESTAMP_QUERY: nothing to check");
        return;
    }
    let mut timers = GpuTimers::new(&gpu, 1);
    for _ in 0..FRAMES {
        timers.begin_frame();
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let writes = timers.compute_pass("a");
        let measured = writes.is_some();
        drop(encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("a"),
            timestamp_writes: writes,
        }));
        assert!(timers.compute_pass("b").is_none(), "budget is one pass");
        timers.resolve(&mut encoder);
        assert!(
            timers.compute_pass("late").is_none(),
            "no passes after resolve"
        );
        gpu.queue.submit([encoder.finish()]);
        timers.end_frame(&gpu);
        if measured {
            wait_idle(&gpu);
        }
    }
    // The pass is empty: Metal skips it and writes no timestamps (both read as 0).
    // Such readings must be discarded, never reported as 0 ms.
    let latest = timers.latest();
    eprintln!("latest: {latest:?}, discarded: {}", timers.discarded());
    if latest.is_empty() {
        assert!(timers.discarded() > 0, "no reading arrived at all");
    } else {
        assert_eq!(latest.len(), 1);
        assert_eq!(latest[0].label, "a");
        assert!(latest[0].gpu_ms > 0.0);
    }
}

/// Records one frame by hand and reports whether its pass got timestamp writes.
fn frame_is_timed(gpu: &Gpu, scene: &mut Scene, timers: &mut GpuTimers) -> bool {
    timers.begin_frame();
    let timed = timers.render_pass("probe").is_some();
    // Give the probe back: the real frame below claims the pass again.
    timers.end_frame(gpu);
    scene.frame(gpu, timers);
    timed
}

#[test]
fn pausing_with_readings_in_flight_drops_them() {
    let Some(gpu) = gpu_or_skip(&GpuRequest::default()) else {
        return;
    };
    if !gpu.caps.timestamp_query {
        eprintln!("no TIMESTAMP_QUERY: nothing to check");
        return;
    }
    let mut scene = Scene::new(&gpu);
    let mut timers = GpuTimers::new(&gpu, 4);
    assert!(timers.is_measuring(), "measuring by default");

    // Back to back: every slot of the ring is recorded, resolving or mapping.
    for _ in 0..FRAMES {
        scene.frame(&gpu, &mut timers);
    }
    timers.set_measuring(false);
    assert!(!timers.is_measuring());
    // Paused: no timestamp writes, and the readings in flight land without being mapped
    // twice (a second `map_async` on a mapped buffer is a validation error, i.e. a panic).
    for i in 0..FRAMES {
        timers.begin_frame();
        assert!(
            timers.render_pass("main").is_none(),
            "paused frame {i} timed"
        );
        timers.end_frame(&gpu);
        scene.frame(&gpu, &mut timers);
        wait_idle(&gpu);
    }
    let before = timers.discarded();

    timers.set_measuring(true);
    assert_eq!(timers.latest(), [], "no reading from before the pause");
    let mut timed = 0;
    for _ in 0..FRAMES {
        if frame_is_timed(&gpu, &mut scene, &mut timers) {
            timed += 1;
        }
        wait_idle(&gpu);
    }
    assert!(timed > 0, "measuring again after the pause");
    assert!(
        timers.latest().iter().any(|t| t.label == "main"),
        "fresh reading after the pause: {:?} (discarded {} → {})",
        timers.latest(),
        before,
        timers.discarded()
    );
}

/// One frame that only clears the target, in a render pass timed as `label`.
fn cleared_frame(gpu: &Gpu, scene: &mut Scene, timers: &mut GpuTimers, label: &'static str) {
    timers.begin_frame();
    let frame = scene.target.acquire(gpu).expect("offscreen never skips");
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("test.clear"),
        });
    let timestamp_writes = timers.render_pass(label);
    drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: frame.view(),
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes,
        occlusion_query_set: None,
        multiview_mask: None,
    }));
    timers.resolve(&mut encoder);
    gpu.queue.submit([encoder.finish()]);
    scene.target.present(gpu, frame);
    timers.end_frame(gpu);
}

#[test]
fn pause_without_frames_then_resume_reads_only_new_frames() {
    let Some(gpu) = gpu_or_skip(&GpuRequest::default()) else {
        return;
    };
    if !gpu.caps.timestamp_query {
        eprintln!("no TIMESTAMP_QUERY: nothing to check");
        return;
    }
    let mut scene = Scene::new(&gpu);
    let mut timers = GpuTimers::new(&gpu, 4);

    // Back to back: readings of "main" are resolving and mapping when the pause starts.
    for _ in 0..FRAMES {
        scene.frame(&gpu, &mut timers);
    }
    timers.set_measuring(false);
    // Still scene: no frame at all while paused. The maps in flight land (and stay mapped)
    // with nobody collecting them.
    wait_idle(&gpu);
    timers.set_measuring(true);
    assert_eq!(timers.latest(), [], "cleared on resume");

    // New frames time a pass with another label: a reading from before the pause would show
    // up as "main".
    let mut fresh = false;
    for i in 0..FRAMES {
        cleared_frame(&gpu, &mut scene, &mut timers, "fresh");
        wait_idle(&gpu);
        let latest = timers.latest();
        assert!(
            latest.iter().all(|t| t.label == "fresh"),
            "frame {i}: reading from before the pause: {latest:?}"
        );
        fresh |= !latest.is_empty();
    }
    assert!(
        fresh,
        "no fresh reading after the resume (discarded {})",
        timers.discarded()
    );
}
