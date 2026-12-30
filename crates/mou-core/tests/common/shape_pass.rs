//! What a shader of the garment as worn makes of it: a compute pass on the buffers it is drawn from,
//! for the tests that hold a shape against the true skin and the cloth. Beside
//! `common/drape_app.rs`.

use glam::Vec4;
use mou_core::App;
use mou_render::wgpu;
use mou_render::wgpu::util::DeviceExt;
use mou_sim::gpu::state::Slot;

use crate::drape_app::wait;

/// The bytes of a buffer the shader reads, of words of four bytes.
pub fn words(all: impl IntoIterator<Item = u32>) -> Vec<u8> {
    all.into_iter().flat_map(u32::to_le_bytes).collect()
}

/// The layout entry of a storage buffer.
fn storage(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

/// The layout of what is read: `buffers` of them, then the field of the skin. Said here and not found
/// by wgpu: an entry need not read every buffer.
fn read_layout(buffers: usize) -> Vec<wgpu::BindGroupLayoutEntry> {
    let visibility = wgpu::ShaderStages::COMPUTE;
    let mut all: Vec<_> = (0..).take(buffers).map(|k| storage(k, true)).collect();
    all.push(wgpu::BindGroupLayoutEntry {
        binding: 7,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    });
    all.push(wgpu::BindGroupLayoutEntry {
        binding: 8,
        visibility,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D3,
            multisampled: false,
        },
        count: None,
    });
    all
}

/// Runs entry `cs_shape` of `source` for `count` places and returns what it wrote in `found`, the
/// storage buffer 0 of group 3. Of group 2 it has the positions at 0, the normals at 1 if `normals`,
/// then `buffers` one after the other, and the field of the skin where `skin.wgsl` has it.
pub fn run(app: &App, source: &str, normals: bool, buffers: &[Vec<u8>], count: usize) -> Vec<Vec4> {
    let device = &app.gpu().device;
    let size = count as u64 * 16;
    let buffer = |usage| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test.found"),
            size,
            usage,
            mapped_at_creation: false,
        })
    };
    let found = buffer(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
    let staging = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("test.shape"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let garment = read_layout(1 + usize::from(normals) + buffers.len());
    let layout = |entries: &[_]| {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("test.shape"),
            entries,
        })
    };
    let layouts = [layout(&garment), layout(&[storage(0, false)])];
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("test.shape"),
        bind_group_layouts: &[None, None, Some(&layouts[0]), Some(&layouts[1])],
        immediate_size: 0,
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("test.shape"),
        layout: Some(&pipeline_layout),
        module: &module,
        entry_point: Some("cs_shape"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let cloth = app.cloth().expect("the device simulates");
    let (field, texture) = cloth.skin().expect("the field of the skin");
    let slot = |s| cloth.buffer(s).expect("a garment").clone();
    let mut read = vec![slot(Slot::Positions)];
    if normals {
        read.push(slot(Slot::Normals));
    }
    read.extend(buffers.iter().map(|bytes| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("test.shape"),
            contents: bytes,
            usage: wgpu::BufferUsages::STORAGE,
        })
    }));
    let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
    let mut entries: Vec<_> = (0..)
        .zip(&read)
        .map(|(k, b)| entry(k, b.as_entire_binding()))
        .collect();
    entries.push(entry(7, field.as_entire_binding()));
    entries.push(entry(8, wgpu::BindingResource::TextureView(texture)));
    let group = |k: usize, entries: &[_]| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("test.shape"),
            layout: &layouts[k],
            entries,
        })
    };
    let garment = group(0, &entries);
    let out = group(1, &[entry(0, found.as_entire_binding())]);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(2, &garment, &[]);
        pass.set_bind_group(3, &out, &[]);
        let groups = u32::try_from(count.div_ceil(64)).expect("a few hundred");
        pass.dispatch_workgroups(groups, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&found, 0, &staging, 0, size);
    app.gpu().queue.submit([encoder.finish()]);
    staging.map_async(wgpu::MapMode::Read, .., |r| r.expect("mapped"));
    wait(app.gpu());
    let data = staging.get_mapped_range(..).expect("mapped").to_vec();
    let float = |b: &[u8]| f32::from_le_bytes(b.try_into().expect("four"));
    data.as_chunks::<16>()
        .0
        .iter()
        .map(|b| Vec4::from_array([0, 4, 8, 12].map(|k| float(&b[k..k + 4]))))
        .collect()
}
