//! The zips of the garment as worn (M8-T12): the data the cloth pass draws the teeth, the
//! folded edges and the stitches from, and the solid parts (sliders, pulls, stops) drawn by
//! `zip.wgsl` between the same vertices of the garment.
//!
//! | Buffer | Stride | Content per element | Read as |
//! | --- | --- | --- | --- |
//! | `vertices` | 16 | [`ClothZipVertex`], one per vertex of the garment | `Float32x4`, slot 4 of the cloth pass |
//! | `parts` | 64 | [`ZipPart`], one per solid part | instance of `zip.wgsl` |
//!
//! The positions and the normals of the garment never leave the GPU: the vertex shader of a part
//! reads them, at the vertices the part is between, from the storage buffers of the solver.

use crate::cloth::ClothBuffers;
use crate::scene_targets::DEPTH_FORMAT;

/// Bytes per vertex in the zip buffer: one [`ClothZipVertex`].
pub const CLOTH_ZIP_STRIDE: u64 = 16;
/// How far from its line a [`ClothZipVertex`] tells of a zip, mm. Must stay `ZIP_REACH` of
/// `cloth.wgsl` (checked by `tests/shaders.rs`).
pub const CLOTH_ZIP_REACH_MM: f32 = 40.0;
/// What is added to the distance from an end of a zip that is open. Must stay `ZIP_OPEN` of
/// `cloth.wgsl` (checked by `tests/shaders.rs`).
pub const CLOTH_ZIP_OPEN_MM: f32 = 16_384.0;

/// One element of the zip buffer: [`CLOTH_ZIP_REACH_MM`] less the distance from the line of the
/// zip on the flat piece, mm (0: none near); how far along it from the end of the slider, and
/// how far from there to the other end, below 0 past them and [`CLOTH_ZIP_OPEN_MM`] more where
/// that end is open; which side of the zip it is, 1 or -1.
pub type ClothZipVertex = [f32; 4];

/// A solid part of a zip, 64 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ZipPart {
    /// Where it is: between vertices 0 and 1 of the garment on one side of the zip and 2 and 3
    /// on the other, both pairs from the slider's end of the zip to the other.
    pub at: [u32; 4],
    /// The same for the place it points to, towards the other end.
    pub to: [u32; 4],
    /// How far between the two vertices of each side: of `at`, then of `to`.
    pub share: [f32; 4],
    /// 0 a slider with its pull, 1 a stop.
    pub kind: u32,
    /// Free; written as 0.
    pub pad: [u32; 3],
}

const PART_STRIDE: u64 = size_of::<ZipPart>() as u64;
const _: () = assert!(PART_STRIDE == 64);

/// How the zip of a fabric looks. Lengths in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZipStyle {
    /// Half of what is seen of the teeth between the two folded edges; 0 for a zip that does
    /// not show: the edges meet.
    pub half_mm: f32,
    /// From a tooth to the next of its side.
    pub pitch_mm: f32,
    /// 1 for metal teeth, 0 for a coil.
    pub metal: f32,
    /// How far from the middle the two rows of stitches are; 0 for none.
    pub stitch_mm: f32,
    /// Colour of the teeth, linear RGB.
    pub teeth: [f32; 3],
    /// Colour of the tape behind them.
    pub tape: [f32; 3],
    /// Colour of the slider and of the stops.
    pub slider: [f32; 3],
    /// Size of the slider: 1 is 8 mm wide with a pull of 21.
    pub slider_size: f32,
}

impl ZipStyle {
    /// Calico: a coil of its colour, the edges topstitched.
    pub const TELA: Self = Self {
        half_mm: 1.7,
        pitch_mm: 1.3,
        metal: 0.0,
        stitch_mm: 6.5,
        teeth: [0.70, 0.62, 0.47],
        tape: [0.50, 0.43, 0.32],
        slider: [0.52, 0.45, 0.33],
        slider_size: 0.75,
    };
}

/// The buffers of the zips of a garment. Their capacity only grows.
#[derive(Debug, Default)]
pub struct ClothZipBuffer {
    vertices: Option<wgpu::Buffer>,
    parts: Option<wgpu::Buffer>,
    part_count: u32,
    drawn: bool,
}

/// The zips of a garment, as the renderer is given them.
#[derive(Clone, Debug)]
pub struct ClothZips {
    pub vertices: wgpu::Buffer,
    pub parts: wgpu::Buffer,
    pub part_count: u32,
}

impl ClothZipBuffer {
    /// Writes one element per vertex of the garment (none: no zip) and the solid parts:
    /// outside the frame, when the garment or its zips change. The renderer must be given the
    /// garment again.
    pub fn write(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vertices: &[ClothZipVertex],
        parts: impl ExactSizeIterator<Item = ZipPart>,
    ) {
        self.drawn = !vertices.is_empty();
        self.part_count = 0;
        if !self.drawn {
            return;
        }
        // The garment drawn rounder than its triangles reads the vertices as storage (D204).
        let usage =
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
        let bytes: &[u8] = bytemuck::cast_slice(vertices);
        let buffer = grown(&mut self.vertices, device, bytes.len() as u64, usage);
        queue.write_buffer(buffer, 0, bytes);
        let size = parts.len() as u64 * PART_STRIDE;
        let buffer = grown(&mut self.parts, device, size, usage);
        let mut at = 0;
        for part in parts {
            queue.write_buffer(buffer, at, bytemuck::bytes_of(&part));
            at += PART_STRIDE;
            self.part_count += 1;
        }
    }

    /// `None` if the garment has no zip.
    pub fn zips(&self) -> Option<ClothZips> {
        let (vertices, parts) = self.vertices.as_ref().zip(self.parts.as_ref())?;
        self.drawn.then(|| ClothZips {
            vertices: vertices.clone(),
            parts: parts.clone(),
            part_count: self.part_count,
        })
    }
}

/// The buffer of `slot`, a new one if it has less than `size` bytes.
fn grown<'a>(
    slot: &'a mut Option<wgpu::Buffer>,
    device: &wgpu::Device,
    size: u64,
    usage: wgpu::BufferUsages,
) -> &'a wgpu::Buffer {
    if slot.as_ref().is_some_and(|b| b.size() < size) {
        *slot = None;
    }
    slot.get_or_insert_with(|| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mou.cloth.zip"),
            size: size.max(PART_STRIDE),
            usage,
            mapped_at_creation: false,
        })
    })
}

/// A vertex of the solids: its place in mm (across the zip, along it from the slider's end, out
/// of the cloth) and which solid it is of; its normal in the same axes.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct SolidVertex {
    at: [f32; 4],
    normal: [f32; 4],
}

/// The body of the slider, its pull (hung at its own origin), the stop.
const BODY: f32 = 0.0;
const PULL: f32 = 1.0;
const STOP: f32 = 2.0;

/// The solids, three vertices per triangle.
#[allow(clippy::too_many_lines)] // a table of outlines
fn solids() -> Vec<SolidVertex> {
    let mut out = Vec::new();
    // The body: wide where the two sides come in, rounded where they are one.
    plate(
        &mut out,
        BODY,
        &[
            [-2.6, -5.0],
            [2.6, -5.0],
            [4.0, -3.6],
            [4.0, 0.5],
            [3.0, 4.2],
            [1.6, 5.4],
            [-1.6, 5.4],
            [-3.0, 4.2],
            [-4.0, 0.5],
            [-4.0, -3.6],
        ],
        [-0.8, 1.9],
        0.8,
    );
    // The bridge the pull hangs from.
    plate(
        &mut out,
        BODY,
        &[
            [-0.9, -3.6],
            [0.9, -3.6],
            [1.1, 0.0],
            [0.9, 3.2],
            [-0.9, 3.2],
            [-1.1, 0.0],
        ],
        [1.7, 3.3],
        0.5,
    );
    // The pull: two arms about the bridge, then a tab with a window.
    for x in [-1.0, 1.0] {
        let arm = |a: f32, b: f32| [x * f32::midpoint(a, b), 0.5 * (b - a)];
        let [middle, half] = arm(1.2, 2.2);
        plate(
            &mut out,
            PULL,
            &[
                [middle - half, -1.2],
                [middle + half, -1.2],
                [middle + half, 5.0],
                [middle - half, 5.0],
            ],
            [-0.5, 0.5],
            0.2,
        );
        let [middle, half] = arm(1.3, 2.7);
        plate(
            &mut out,
            PULL,
            &[
                [middle - half, 4.8],
                [middle + half, 4.8],
                [middle + half, 14.0],
                [middle - half, 14.0],
            ],
            [-0.55, 0.55],
            0.25,
        );
    }
    plate(
        &mut out,
        PULL,
        &[[-2.2, -2.0], [2.2, -2.0], [2.2, -1.0], [-2.2, -1.0]],
        [-0.5, 0.5],
        0.2,
    );
    plate(
        &mut out,
        PULL,
        &[[-2.7, 4.2], [2.7, 4.2], [2.7, 6.4], [-2.7, 6.4]],
        [-0.6, 0.6],
        0.25,
    );
    plate(
        &mut out,
        PULL,
        &[
            [-2.7, 13.4],
            [2.7, 13.4],
            [2.7, 19.2],
            [1.6, 20.6],
            [-1.6, 20.6],
            [-2.7, 19.2],
        ],
        [-0.6, 0.6],
        0.3,
    );
    plate(
        &mut out,
        STOP,
        &[
            [-2.6, -1.0],
            [-2.2, -1.4],
            [2.2, -1.4],
            [2.6, -1.0],
            [2.6, 1.0],
            [2.2, 1.4],
            [-2.2, 1.4],
            [-2.6, 1.0],
        ],
        [-0.5, 1.2],
        0.5,
    );
    out
}

/// A plate of convex `outline` (counter-clockwise seen from outside) between the heights `z`,
/// its upper rim cut back by `bevel`. Nobody sees its lower face.
fn plate(out: &mut Vec<SolidVertex>, solid: f32, outline: &[[f32; 2]], z: [f32; 2], bevel: f32) {
    let n = outline.len();
    let [low, high] = z;
    #[allow(clippy::cast_precision_loss)] // a few corners
    let middle = {
        let sum = outline
            .iter()
            .fold([0.0; 2], |s, p| [s[0] + p[0], s[1] + p[1]]);
        [sum[0] / n as f32, sum[1] / n as f32]
    };
    let inner = |p: [f32; 2]| {
        let away = [p[0] - middle[0], p[1] - middle[1]];
        let len = away[0].hypot(away[1]).max(1e-3);
        let k = (1.0 - bevel / len).max(0.1);
        [middle[0] + away[0] * k, middle[1] + away[1] * k]
    };
    let mut push = |p: [f32; 2], h: f32, normal: [f32; 3]| {
        out.push(SolidVertex {
            at: [p[0], p[1], h, solid],
            normal: [normal[0], normal[1], normal[2], 0.0],
        });
    };
    for k in 0..n {
        let (a, b) = (outline[k], outline[(k + 1) % n]);
        let (ia, ib) = (inner(a), inner(b));
        let along = [b[0] - a[0], b[1] - a[1]];
        let len = along[0].hypot(along[1]).max(1e-3);
        let side = [along[1] / len, -along[0] / len];
        let up = [0.0, 0.0, 1.0];
        let slope = std::f32::consts::FRAC_1_SQRT_2;
        let tilted = [side[0] * slope, side[1] * slope, slope];
        let flat = [side[0], side[1], 0.0];
        let rim = high - bevel;
        for (p, h, normal) in [
            (ia, high, up),
            (ib, high, up),
            (middle, high, up),
            (a, rim, tilted),
            (b, rim, tilted),
            (ib, high, tilted),
            (a, rim, tilted),
            (ib, high, tilted),
            (ia, high, tilted),
            (a, low, flat),
            (b, low, flat),
            (b, rim, flat),
            (a, low, flat),
            (b, rim, flat),
            (a, rim, flat),
        ] {
            push(p, h, normal);
        }
    }
}

/// The pipeline of the solid parts.
pub(crate) struct ZipPass {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    solids: wgpu::Buffer,
    solid_count: u32,
    /// The positions and the normals of the garment given last, if it has a zip.
    garment: Option<wgpu::BindGroup>,
}

impl ZipPass {
    /// `globals` is group 0, `cloth` the uniform of the cloth pass, group 1.
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        globals: &wgpu::BindGroupLayout,
        cloth: &wgpu::BindGroupLayout,
        color_format: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        let storage = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(16),
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mou.zip"),
            entries: &[storage(0), storage(1)],
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/zip.wgsl"));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mou.zip"),
            bind_group_layouts: &[Some(globals), Some(cloth), Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("mou.zip"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<SolidVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4],
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: PART_STRIDE,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![
                            2 => Uint32x4, 3 => Uint32x4, 4 => Float32x4, 5 => Uint32
                        ],
                    }),
                ],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: samples,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let vertices = solids();
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mou.zip.solids"),
            size: (vertices.len() * size_of::<SolidVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&vertices));
        Self {
            pipeline,
            layout,
            solids: buffer,
            solid_count: u32::try_from(vertices.len()).expect("a few hundred vertices"),
            garment: None,
        }
    }

    /// The garment changed: outside the frame.
    pub(crate) fn set(&mut self, device: &wgpu::Device, cloth: Option<&ClothBuffers>) {
        self.garment = cloth.filter(|c| c.zips.is_some()).map(|c| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("mou.zip"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: c.positions.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: c.normals.as_entire_binding(),
                    },
                ],
            })
        });
    }

    /// Draws the solid parts; expects groups 0 and 1 of the cloth pass bound.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, zips: &ClothZips) {
        let Some(garment) = self.garment.as_ref().filter(|_| zips.part_count > 0) else {
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(2, garment, &[]);
        pass.set_vertex_buffer(0, self.solids.slice(..));
        pass.set_vertex_buffer(1, zips.parts.slice(..));
        pass.draw(0..self.solid_count, 0..zips.part_count);
    }
}
