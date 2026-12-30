//! The shape of a waistband on the garment as worn (M8-T17, D190): a straight strip of cloth, as
//! it is cut. `band.wgsl` is run in a compute pass on the buffers it draws from, and what it says
//! is held against the true skin (the BVH of the body, never the field).
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;

use drape_app::{Clock, Skin, app_sized, gpu_or_skip, wait};
use glam::Vec3;
use mou_core::{App, Command, CurveId, Edit};
use mou_mesh::bvh::Bvh;
use mou_render::wgpu::util::DeviceExt;
use mou_render::{PhysicalSize, wgpu};
use mou_sim::gpu::state::Slot;

const PANTALONI: &str = include_str!("../../../tests/golden/pantaloni/project.json");
const GUIDATA: &str = include_str!("../../../tests/golden/gonna-guidata/project.json");
const RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");

/// Rows up the band that are looked at, the border and the top among them.
const ROWS: u32 = 17;

/// The module of the pass, and an entry that writes the inner side of band 0 row by row.
fn source() -> String {
    format!(
        "{}\n{}\n{}\n
@group(3) @binding(0) var<storage, read_write> found: array<vec4<f32>>;

@compute @workgroup_size(64)
fn cs_shape(@builtin(global_invocation_id) id: vec3<u32>) {{
    let head = heads[0];
    if id.x >= head.ring * {ROWS}u {{
        return;
    }}
    let row = id.x / head.ring;
    let h = head.height * f32(row) / f32({ROWS}u - 1u);
    found[id.x] = vec4<f32>(stand(head, i32(id.x % head.ring), h).at, 1.0);
}}
",
        include_str!("../../mou-render/src/shaders/cloth.wgsl"),
        include_str!("../../mou-render/src/shaders/skin.wgsl"),
        include_str!("../../mou-render/src/shaders/band.wgsl"),
    )
}

/// The inner side of the band of `app`: [`ROWS`] rows from the border to the top, each once round.
fn shape(app: &App) -> Vec<Vec<Vec3>> {
    let (gpu, bands) = (app.gpu(), app.engine().scene().drape.bands());
    let device = &gpu.device;
    let storage = |bytes: &[u8]| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("test.band"),
            contents: bytes,
            usage: wgpu::BufferUsages::STORAGE,
        })
    };
    // The eight words of `BandColumn` and of `BandHead`, as the shader has them.
    let columns = bands.columns.iter().flat_map(|c| {
        let floats = [c.share, c.along, c.lift, c.cap, c.joint].map(f32::to_bits);
        c.at.into_iter().chain(floats).chain([c.ring.to_bits()])
    });
    let heads = bands.heads.iter().flat_map(|h| {
        let floats = [h.height_mm, h.up, h.button, h.open].map(f32::to_bits);
        h.columns.into_iter().chain([h.first, h.ring]).chain(floats)
    });
    let columns = storage(&columns.flat_map(u32::to_le_bytes).collect::<Vec<u8>>());
    let heads = storage(&heads.flat_map(u32::to_le_bytes).collect::<Vec<u8>>());
    let ring = bands.heads[0].ring;
    let size = u64::from(ring * ROWS) * 16;
    let buffer = |usage| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test.band.found"),
            size,
            usage,
            mapped_at_creation: false,
        })
    };
    let found = buffer(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
    let staging = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("test.band"),
        source: wgpu::ShaderSource::Wgsl(source().into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("test.band"),
        layout: None,
        module: &module,
        entry_point: Some("cs_shape"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let cloth = app.cloth().expect("the device simulates");
    let (field, texture) = cloth.skin().expect("the field of the skin");
    let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
    let group = |k, entries: &[_]| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("test.band"),
            layout: &pipeline.get_bind_group_layout(k),
            entries,
        })
    };
    let positions = cloth.buffer(Slot::Positions).expect("a garment");
    let garment = group(
        2,
        &[
            entry(0, positions.as_entire_binding()),
            entry(1, columns.as_entire_binding()),
            entry(2, heads.as_entire_binding()),
            // Where `skin.wgsl` has them.
            entry(7, field.as_entire_binding()),
            entry(8, wgpu::BindingResource::TextureView(texture)),
        ],
    );
    let out = group(3, &[entry(0, found.as_entire_binding())]);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(2, &garment, &[]);
        pass.set_bind_group(3, &out, &[]);
        pass.dispatch_workgroups((ring * ROWS).div_ceil(64), 1, 1);
    }
    encoder.copy_buffer_to_buffer(&found, 0, &staging, 0, size);
    gpu.queue.submit([encoder.finish()]);
    staging.map_async(wgpu::MapMode::Read, .., |r| r.expect("mapped"));
    wait(gpu);
    let data = staging.get_mapped_range(..).expect("mapped").to_vec();
    let float = |b: &[u8]| f32::from_le_bytes(b.try_into().expect("four"));
    let point = |b: &[u8]| Vec3::new(float(&b[..4]), float(&b[4..8]), float(&b[8..12]));
    let all: Vec<Vec3> = data.as_chunks::<16>().0.iter().map(|b| point(b)).collect();
    all.chunks(ring as usize).map(<[Vec3]>::to_vec).collect()
}

fn skin(app: &App) -> Skin<'_> {
    let body = &app.engine().scene().body;
    Skin {
        topo: body.topology(),
        pos: body.skin_positions(),
        normals: body.skin_normals(),
        bvh: Bvh::build(body.topology(), body.skin_positions()),
    }
}

/// How wide a row is from the front (x), how deep from the side (z), how long all round, mm.
fn measures(row: &[Vec3]) -> [f32; 3] {
    let across = |of: fn(&Vec3) -> f32| {
        let (low, high) = row
            .iter()
            .map(of)
            .fold((f32::MAX, f32::MIN), |m, v| (m.0.min(v), m.1.max(v)));
        high - low
    };
    let round = (0..row.len()).map(|i| row[i].distance(row[(i + 1) % row.len()]));
    [across(|p| p.x), across(|p| p.z), round.sum()]
}

fn band(app: &mut App, mm: f64) {
    let engine = app.engine_mut();
    let edit = Edit::SetBand {
        curve: CurveId(0),
        mm: Some(mm),
    };
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    engine.settle();
}

/// Straight as it is cut: its top as wide as its foot, or wider where the body asks for it, and
/// never nearer than 1 mm to the skin.
#[test]
fn the_band_is_straight_and_clear_of_the_skin() {
    let mut failures = Vec::new();
    for (name, json) in [
        ("pantaloni", PANTALONI),
        ("guidata", GUIDATA),
        ("ruota", RUOTA),
    ] {
        // With 5 mm of ease the waist is longer than the body and sits lower on it.
        for (size, ease) in [
            (38, 0.0),
            (46, 0.0),
            (54, 0.0),
            (38, 5.0),
            (46, 5.0),
            (54, 5.0),
        ] {
            let Some(gpu) = gpu_or_skip() else { return };
            let mut app = app_sized(gpu, json, PhysicalSize::new(128, 128), size);
            app.set_drape_speed(4.0);
            app.engine_mut().submit(Command::Edit {
                edit: Edit::SetEase { mm: ease },
                gesture: None,
            });
            band(&mut app, 40.0);
            app.engine_mut().submit(Command::SetWorn { on: true });
            let mut clock = Clock(0.0);
            clock.frame(&mut app);
            clock.until_still(&mut app);
            for mm in [20.0, 40.0, 80.0] {
                band(&mut app, mm);
                clock.frame(&mut app);
                let rows = shape(&app);
                let skin = skin(&app);
                let (foot, top) = (measures(&rows[0]), measures(&rows[rows.len() - 1]));
                // The border itself is of the garment, which has its own test.
                let above = |row: usize| mm * row as f64 / f64::from(ROWS - 1) >= 8.0;
                let mut least = (f32::MAX, 0, Vec3::ZERO);
                for (k, row) in rows.iter().enumerate().filter(|(k, _)| above(*k)) {
                    for p in row {
                        let d = skin.signed(*p).unwrap_or(f32::MAX);
                        if d < least.0 {
                            least = (d, k, *p);
                        }
                    }
                }
                let what = format!("{name} {size}, ease {ease}, {mm} high");
                println!(
                    "{what}: wide {:+.1}, deep {:+.1}, round {:+.1} mm from foot to top; {:.2} mm from the skin at row {} {:.0}",
                    top[0] - foot[0],
                    top[1] - foot[1],
                    top[2] - foot[2],
                    least.0,
                    least.1,
                    least.2
                );
                if top[0] < foot[0] - 2.0 || top[1] < foot[1] - 2.0 {
                    failures.push(format!("{what}: narrower at the top"));
                }
                if least.0 < 1.0 {
                    failures.push(format!("{what}: {:.2} mm from the skin", least.0));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
