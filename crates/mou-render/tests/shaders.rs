//! Validates `body.wgsl` and `lines.wgsl` against the interface of D25.
//!
//! The text checks run everywhere. The GPU checks create the modules and one pipeline
//! each on a real device (naga validates there); without an adapter they print a warning
//! and pass, unless `MOU_REQUIRE_GPU=1` is set. Pixel tests arrive with the renderer.
#![cfg(not(target_arch = "wasm32"))]

use mou_render::wgpu;
use mou_render::{Gpu, GpuError, GpuRequest};

const BODY_WGSL: &str = include_str!("../src/shaders/body.wgsl");
const LINES_WGSL: &str = include_str!("../src/shaders/lines.wgsl");
const PIECES_WGSL: &str = include_str!("../src/shaders/pieces.wgsl");
const CLOTH_WGSL: &str = include_str!("../src/shaders/cloth.wgsl");
const ZIP_WGSL: &str = include_str!("../src/shaders/zip.wgsl");

/// Size of `Globals` fixed by D25.
const GLOBALS_SIZE: u64 = 192;
/// Stride of the body position and normal buffers (D25).
const BODY_STRIDE: u64 = 16;
/// Size of one line instance (D25).
const LINE_INSTANCE_SIZE: u64 = 32;
const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const MSAA_SAMPLES: u32 = 4;

/// Fields of `Globals` in the order of D25.
const GLOBALS_FIELDS: [&str; 10] = [
    "view_proj: mat4x4<f32>",
    "view: mat4x4<f32>",
    "eye: vec3<f32>",
    "mirror_tint: f32",
    "viewport_px: vec2<f32>",
    "px_scale: f32",
    "line_bias_mm: f32",
    "light_dir: vec3<f32>",
    "body_depth_mm: f32",
    "body_color: vec4<f32>",
];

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

/// Fields of `struct Globals`, one per line, without the trailing comma; comments skipped.
fn globals_fields(source: &str) -> Vec<&str> {
    let start = source
        .find("struct Globals {")
        .expect("struct Globals declared");
    let body = &source[start + "struct Globals {".len()..];
    let end = body.find('}').expect("struct Globals closed");
    body[..end]
        .lines()
        .map(|line| line.trim().trim_end_matches(','))
        .filter(|line| !line.is_empty() && !line.starts_with("//"))
        .collect()
}

/// Runs `build` inside a validation error scope and returns the error it raised, if any.
fn validation_error<T>(device: &wgpu::Device, build: impl FnOnce() -> T) -> Option<String> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let object = build();
    let error = pollster::block_on(scope.pop());
    drop(object);
    error.map(|e| e.to_string())
}

fn module(device: &wgpu::Device, label: &str, source: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

fn pipeline_layout(device: &wgpu::Device, globals_size: u64) -> wgpu::PipelineLayout {
    let globals = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("test.globals"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(globals_size),
            },
            count: None,
        }],
    });
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("test"),
        bind_group_layouts: &[Some(&globals)],
        immediate_size: 0,
    })
}

fn multisample() -> wgpu::MultisampleState {
    wgpu::MultisampleState {
        count: MSAA_SAMPLES,
        ..Default::default()
    }
}

/// Reversed depth (D15): nearer is greater.
fn depth(write: bool) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(write),
        depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    }
}

/// The body pipeline as D25 describes it: two 16-byte vertex buffers, opaque, depth write.
fn body_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    globals_size: u64,
) -> wgpu::RenderPipeline {
    let layout = pipeline_layout(device, globals_size);
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("test.body"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: BODY_STRIDE,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: BODY_STRIDE,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![1 => Float32x3],
                }),
            ],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(depth(true)),
        multisample: multisample(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(COLOR_FORMAT.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The line pipeline as D25 describes it: 32-byte instances, premultiplied blending,
/// depth test without depth write.
fn lines_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    globals_size: u64,
) -> wgpu::RenderPipeline {
    let layout = pipeline_layout(device, globals_size);
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("test.lines"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: LINE_INSTANCE_SIZE,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x3,
                    1 => Float32,
                    2 => Float32x3,
                    3 => Unorm8x4,
                ],
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(depth(false)),
        multisample: multisample(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: COLOR_FORMAT,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[test]
fn globals_match_d25_in_both_shaders() {
    assert_eq!(globals_fields(BODY_WGSL), GLOBALS_FIELDS, "body.wgsl");
    assert_eq!(globals_fields(LINES_WGSL), GLOBALS_FIELDS, "lines.wgsl");
    assert_eq!(globals_fields(PIECES_WGSL), GLOBALS_FIELDS, "pieces.wgsl");
    assert_eq!(globals_fields(CLOTH_WGSL), GLOBALS_FIELDS, "cloth.wgsl");
    assert_eq!(globals_fields(ZIP_WGSL), GLOBALS_FIELDS, "zip.wgsl");
}

/// What the two shaders share is written twice, for want of an include.
#[test]
fn the_zip_shader_agrees_with_the_cloth_shader() {
    for (start, end) in [
        ("struct Cloth {", "\n}\n"),
        ("fn metal(", "\n}\n"),
        ("const SKY_LIGHT", ";"),
        ("const GROUND_LIGHT", ";"),
        ("const SUN_LIGHT", ";"),
    ] {
        let part = |source: &'static str| {
            let from = source.find(start).expect(start);
            let len = source[from..].find(end).expect(end);
            &source[from..from + len]
        };
        assert_eq!(part(CLOTH_WGSL), part(ZIP_WGSL), "{start}");
    }
}

#[test]
fn the_zips_are_read_as_they_are_written() {
    for line in [
        format!(
            "const ZIP_REACH: f32 = {:.1};",
            mou_render::CLOTH_ZIP_REACH_MM
        ),
        format!(
            "const ZIP_OPEN: f32 = {:.1};",
            mou_render::CLOTH_ZIP_OPEN_MM
        ),
    ] {
        assert!(CLOTH_WGSL.contains(&line), "cloth.wgsl: {line}");
    }
}

#[test]
fn the_reach_of_the_trim_is_that_of_the_buffer() {
    let line = format!(
        "const TRIM_REACH: f32 = {:.1};",
        mou_render::CLOTH_TRIM_REACH_MM
    );
    assert!(CLOTH_WGSL.contains(&line), "cloth.wgsl: {line}");
}

#[test]
fn a_vertex_off_the_lattice_is_the_same_in_the_shader() {
    let smooth = include_str!("../src/shaders/cloth_smooth.wgsl");
    let line = format!(
        "const AROUND_NONE: u32 = {:#x}u;",
        mou_render::CLOTH_AROUND_NONE
    );
    assert!(smooth.contains(&line), "cloth_smooth.wgsl: {line}");
}

#[test]
fn the_garment_is_lifted_as_far_as_the_shader_says() {
    let smooth = include_str!("../src/shaders/cloth_smooth.wgsl");
    for (name, mm) in [
        ("LIFT_MM", mou_render::CLOTH_LIFT_MM),
        ("LIFT_EDGE_MM", mou_render::CLOTH_LIFT_EDGE_MM),
        ("LIFT_EDGE_WIDTH_MM", mou_render::CLOTH_LIFT_EDGE_WIDTH_MM),
    ] {
        let line = format!("const {name}: f32 = {mm:.1};");
        assert!(smooth.contains(&line), "cloth_smooth.wgsl: {line}");
    }
}

#[test]
fn vertex_attribute_offsets_fill_one_line_instance() {
    // `vertex_attr_array!` packs attributes in order: a (12) + width (4) + b (12) + colour (4).
    let attributes = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32,
        2 => Float32x3,
        3 => Unorm8x4,
    ];
    let offsets: Vec<u64> = attributes.iter().map(|a| a.offset).collect();
    assert_eq!(offsets, [0, 12, 16, 28]);
    let last = attributes[3];
    assert_eq!(last.offset + last.format.size(), LINE_INSTANCE_SIZE);
}

#[test]
fn shader_modules_pass_validation() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    eprintln!(
        "adapter: {} ({:?})",
        gpu.caps.adapter_name, gpu.caps.backend
    );
    for (label, source) in [
        ("body.wgsl", BODY_WGSL),
        ("lines.wgsl", LINES_WGSL),
        ("pieces.wgsl", PIECES_WGSL),
        ("cloth.wgsl", CLOTH_WGSL),
        ("zip.wgsl", ZIP_WGSL),
    ] {
        let error = validation_error(&gpu.device, || module(&gpu.device, label, source));
        assert_eq!(error, None, "{label}");
    }
}

#[test]
fn pipelines_accept_the_d25_layouts() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let device = &gpu.device;
    let body = module(device, "body.wgsl", BODY_WGSL);
    let lines = module(device, "lines.wgsl", LINES_WGSL);

    let error = validation_error(device, || body_pipeline(device, &body, GLOBALS_SIZE));
    assert_eq!(error, None, "body pipeline");
    let error = validation_error(device, || lines_pipeline(device, &lines, GLOBALS_SIZE));
    assert_eq!(error, None, "lines pipeline");
}

#[test]
fn globals_are_exactly_192_bytes() {
    // A uniform struct is a multiple of 16 bytes: if the shaders needed 192 bytes or
    // less the 192-byte layout would pass (checked above), and if they needed 176 or
    // less this one would pass too.
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let device = &gpu.device;
    let body = module(device, "body.wgsl", BODY_WGSL);
    let lines = module(device, "lines.wgsl", LINES_WGSL);

    let too_small = GLOBALS_SIZE - 16;
    let error = validation_error(device, || body_pipeline(device, &body, too_small));
    assert!(error.is_some(), "body.wgsl accepted a 176-byte Globals");
    let error = validation_error(device, || lines_pipeline(device, &lines, too_small));
    assert!(error.is_some(), "lines.wgsl accepted a 176-byte Globals");
}

#[test]
fn pieces_pipeline_accepts_its_layout() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let device = &gpu.device;
    let shader = module(device, "pieces.wgsl", PIECES_WGSL);
    let build = |globals_size| {
        let layout = pipeline_layout(device, globals_size);
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("test.pieces"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: BODY_STRIDE,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: BODY_STRIDE,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![1 => Float32x3],
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: 4,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![2 => Unorm8x4],
                    }),
                ],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth(false)),
            multisample: multisample(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR_FORMAT,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    assert_eq!(validation_error(device, || build(GLOBALS_SIZE)), None);
    assert!(validation_error(device, || build(GLOBALS_SIZE - 16)).is_some());
}
