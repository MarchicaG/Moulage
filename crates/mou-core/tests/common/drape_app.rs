//! What the tests of the fall share (M4-T17, M4-T19): an app with a garment at a size, the
//! 60 Hz frame loop with the GPU waited for, the true skin (the BVH of the body, never the
//! field) and the positions of the garment read back from the GPU (the feature `test-util`
//! of `mou-sim` gives its buffers `COPY_SRC`, D71).

use glam::{Vec3, Vec3A};
use mou_core::{App, Command, DrapeState, GestureId, Mode, ViewPreset};
use mou_mesh::bvh::Bvh;
use mou_mesh::topology::Topology;
use mou_render::wgpu;
use mou_render::{FrameTarget, Gpu, GpuError, GpuRequest, OffscreenTarget, PhysicalSize};
use mou_sim::gpu::state::Slot;

pub const FRAME_MS: f64 = 1000.0 / 60.0;
/// The fall is given up after this many frames.
pub const GIVE_UP: u32 = 60 * 20;
/// How far from the skin a vertex is looked for, mm.
pub const REACH_MM: f32 = 30.0;
/// [`Clock::steady`]: redraws of one scene that must agree in a row, the real time between
/// two (the agreement spans `(STEADY_IN_A_ROW - 1) * STEADY_PAUSE`), and the most it makes.
pub const STEADY_IN_A_ROW: u32 = 5;
pub const STEADY_PAUSE: std::time::Duration = std::time::Duration::from_millis(10);
pub const STEADY_MAX_REDRAWS: u32 = 200;

pub fn gpu_or_skip() -> Option<Gpu> {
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

pub fn wait(gpu: &Gpu) {
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
}

/// An app with `json` at the body size `body`, seen from the front, in the body mode.
pub fn app_sized(gpu: Gpu, json: &str, size: PhysicalSize, body: u32) -> App {
    let target = FrameTarget::Offscreen(OffscreenTarget::new(&gpu, size));
    let mut app = App::new(gpu, target, size);
    let engine = app.engine_mut();
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    engine.submit(Command::ApplySize {
        size: body,
        gesture: GestureId(9000),
    });
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.submit(Command::CameraView {
        view: ViewPreset::Front,
    });
    engine.settle();
    app
}

/// The frame loop at 60 Hz, the GPU waited for after every frame as vsync would.
pub struct Clock(pub f64);

impl Clock {
    pub fn frame(&mut self, app: &mut App) {
        self.tick(app, FRAME_MS);
    }

    /// One frame `dt_ms` after the last.
    pub fn tick(&mut self, app: &mut App, dt_ms: f64) {
        self.0 += dt_ms;
        app.frame(self.0);
        wait(app.gpu());
    }

    /// The image of the scene as it is, once the GPU draws it the same way every time:
    /// frames with nothing changed are drawn again (`body_color`, the colour the body is drawn
    /// in already, set again to ask for the redraw), [`STEADY_PAUSE`] apart, until
    /// [`STEADY_IN_A_ROW`] of them agree to the byte, read by `read`; panics past
    /// [`STEADY_MAX_REDRAWS`].
    ///
    /// The same scene drawn again is not always the same to the byte. On the Apple GPU of
    /// the development machine the draws of the first few milliseconds of real time after
    /// the first frame of an app (not a number of frames: after a pause the second frame is
    /// already steady), and now and then one draw under load (other GPU processes), come out
    /// with a handful of pixels 1 unit off in one channel, all over the body; the CPU state
    /// and every input of the renderer are unchanged. A test that shot one image in those
    /// milliseconds and compared it to the byte with one shot after them failed under load.
    pub fn steady(
        &mut self,
        app: &mut App,
        body_color: [f32; 4],
        read: fn(&App) -> Vec<u8>,
    ) -> Vec<u8> {
        let mut last = read(app);
        let mut same = 1;
        for _ in 0..STEADY_MAX_REDRAWS {
            std::thread::sleep(STEADY_PAUSE);
            app.set_body_color(body_color);
            self.frame(app);
            let now = read(app);
            same = if now == last { same + 1 } else { 1 };
            last = now;
            if same == STEADY_IN_A_ROW {
                return last;
            }
        }
        panic!(
            "{STEADY_MAX_REDRAWS} redraws of one scene never agree {STEADY_IN_A_ROW} times in a row"
        );
    }

    /// Frames until the garment is still, the states seen on the way (each once, in order)
    /// and the frames it took; panics past [`GIVE_UP`].
    pub fn until_still(&mut self, app: &mut App) -> (Vec<DrapeState>, u32) {
        let mut seen = Vec::new();
        for frame in 1..=GIVE_UP {
            self.frame(app);
            let state = app.engine().drape_view().state;
            if seen.last() != Some(&state) {
                seen.push(state);
            }
            if state == (DrapeState::Still {}) {
                return (seen, frame);
            }
        }
        panic!("not still after {GIVE_UP} frames: {seen:?}");
    }
}

/// The true skin: the mesh of the body and its BVH.
pub struct Skin<'a> {
    pub topo: &'a Topology,
    pub pos: &'a [Vec3A],
    pub normals: &'a [Vec3A],
    pub bvh: Bvh,
}

impl Skin<'_> {
    /// Signed distance of `p` from the skin, mm (negative inside), the side from the normal
    /// interpolated at the nearest point; `None` past [`REACH_MM`].
    pub fn signed(&self, p: Vec3) -> Option<f32> {
        let at = Vec3A::from(p);
        let hit = self
            .bvh
            .closest_point(self.topo, self.pos, at, REACH_MM, |_| true)?;
        let [a, b, c] = self.topo.face_vertices(hit.point.face);
        let [w0, w1, w2] = hit.point.barycentric();
        let normal = self.normals[a.0 as usize] * w0
            + self.normals[b.0 as usize] * w1
            + self.normals[c.0 as usize] * w2;
        let inside = (at - hit.position).dot(normal) < 0.0;
        Some(if inside { -hit.dist } else { hit.dist })
    }
}

/// The positions of the garment of `app`, read back from the GPU.
pub fn positions(app: &App) -> Vec<Vec3> {
    per_vertex(app, Slot::Positions)
}

/// The first three numbers of every vertex in `slot`, one of four numbers a vertex.
pub fn per_vertex(app: &App, slot: Slot) -> Vec<Vec3> {
    let gpu = app.gpu();
    let cloth = app.cloth().expect("the device simulates");
    let buffer = cloth.buffer(slot).expect("a garment");
    let bytes = u64::from(cloth.vertex_count()) * 16;
    let staging = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test.readback"),
        size: bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, bytes);
    gpu.queue.submit([encoder.finish()]);
    staging.map_async(wgpu::MapMode::Read, .., |r| r.expect("mapped"));
    wait(gpu);
    let data = staging.get_mapped_range(..).expect("mapped").to_vec();
    let float = |at: usize| f32::from_le_bytes(data[at..at + 4].try_into().expect("four"));
    (0..data.len() / 16)
        .map(|v| Vec3::new(float(16 * v), float(16 * v + 4), float(16 * v + 8)))
        .collect()
}
