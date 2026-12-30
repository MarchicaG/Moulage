//! The shirt collar of the garment as worn (M10): the stand, the fall and the button, drawn by
//! `collar.wgsl` in the light and the stitches of `cloth.wgsl`.
//!
//! | Buffer | Stride | Content per element |
//! | --- | --- | --- |
//! | `points` | 32 | [`CollarPoint`]: a point on a triangle of the garment |
//! | `guides` | 48 | [`CollarGuide`]: a line across the fall |
//! | `columns` | 32 | [`CollarColumn`], one instance each: the stands, then the falls |
//! | `heads` | 48 | [`CollarHead`], one per collar |
//!
//! Where the collar is comes from the positions and the normals of the solver and from the field of the
//! skin ([`ClothSkin`]), in the vertex shader. Nothing of it passes through the CPU and nothing is
//! written while the garment moves.

use std::f32::consts::{FRAC_PI_2, PI};

use crate::band::{ClothSkin, DISC, DiscVertex, disc, skin_layout};
use crate::cloth::ClothBuffers;
use crate::scene_targets::DEPTH_FORMAT;

/// A point of the garment, 32 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CollarPoint {
    /// Three of its vertices.
    pub at: [u32; 3],
    pub pad: u32,
    /// How much of each: together 1.
    pub share: [f32; 3],
    pub pad2: u32,
}

/// A line across the fall, 48 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CollarGuide {
    /// Where it turns over the stand: a point of the ring and how far to the next.
    pub ring: f32,
    /// How many layers of the stand are under the one it is sewn to: from 0 to 1.
    pub base: f32,
    /// How many layers there are from side to side of the turn.
    pub wide: f32,
    pub deep_mm: f32,
    /// Its two ends on the flat fall, mm.
    pub rest: [f32; 4],
    /// How far they are from the front edge, mm.
    pub from_front_mm: [f32; 2],
    /// The first of the eight points of its way on the garment.
    pub way: u32,
    pub pad: u32,
}

/// A line drawn, 32 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CollarColumn {
    /// On the stand a point of the ring, on the fall a guide, and how far to the next.
    pub at: f32,
    /// How far along the piece, mm.
    pub along_mm: f32,
    /// How high the stand is there, mm.
    pub tall_mm: f32,
    /// How many layers of the stand it lies on: from 0 to 1.
    pub lift: f32,
    /// 0, or an end of the strip, closed: -1 the left one, 1 the right one.
    pub cap: f32,
    pub head: u32,
    /// 1 for the last of its strip.
    pub last: u32,
    pub pad: u32,
}

/// A collar, 48 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CollarHead {
    /// The points of the neckline: the first, and how many, once round.
    pub ring: [u32; 2],
    /// Its guides: the first, and how many.
    pub guides: [u32; 2],
    pub stand_mm: f32,
    /// 0 for no button.
    pub button_mm: f32,
    /// The buttonhole: how far along the stand its left end is, and how long it is, mm.
    pub hole_mm: [f32; 2],
    /// How long the stand is, and what it has past each centre front, mm.
    pub len_mm: f32,
    pub lap_mm: f32,
    pub pad: [f32; 2],
}

const POINT: u64 = 32;
const GUIDE: u64 = 48;
const COLUMN: u64 = 32;
const HEAD: u64 = 48;
const _: () = assert!(size_of::<CollarPoint>() as u64 == POINT);
const _: () = assert!(size_of::<CollarGuide>() as u64 == GUIDE);
const _: () = assert!(size_of::<CollarColumn>() as u64 == COLUMN);
const _: () = assert!(size_of::<CollarHead>() as u64 == HEAD);

/// The collars of a garment, as the renderer is given them.
#[derive(Clone, Debug)]
pub struct ClothCollars {
    pub points: wgpu::Buffer,
    pub guides: wgpu::Buffer,
    pub columns: wgpu::Buffer,
    pub heads: wgpu::Buffer,
    /// How many of the columns are of the stands, and how many there are.
    pub falls: u32,
    pub column_count: u32,
    pub head_count: u32,
    pub skin: ClothSkin,
}

/// What [`ClothCollarBuffer::write`] writes.
#[derive(Clone, Copy, Debug)]
pub struct CollarData<'a> {
    pub points: &'a [CollarPoint],
    pub guides: &'a [CollarGuide],
    /// Those of the stands, then from `falls` on those of the falls.
    pub columns: &'a [CollarColumn],
    pub falls: u32,
    pub heads: &'a [CollarHead],
}

/// The buffers of the collars of a garment. Their capacity only grows.
#[derive(Debug, Default)]
pub struct ClothCollarBuffer {
    /// Points, guides, columns, heads.
    buffers: [Option<wgpu::Buffer>; 4],
    falls: u32,
    column_count: u32,
    head_count: u32,
}

impl ClothCollarBuffer {
    /// Writes the collars (none: nothing is drawn), outside the frame. Whether the renderer must be
    /// given the garment again.
    ///
    /// # Panics
    ///
    /// If a count does not fit in `u32`.
    pub fn write(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        data: &CollarData<'_>,
    ) -> bool {
        let count = |n: usize| u32::try_from(n).expect("a few hundred");
        let counts = [
            data.falls,
            count(data.columns.len()),
            count(data.heads.len()),
        ];
        let mut changed = counts != [self.falls, self.column_count, self.head_count];
        [self.falls, self.column_count, self.head_count] = counts;
        let bytes: [&[u8]; 4] = [
            bytemuck::cast_slice(data.points),
            bytemuck::cast_slice(data.guides),
            bytemuck::cast_slice(data.columns),
            bytemuck::cast_slice(data.heads),
        ];
        for (slot, bytes) in self.buffers.iter_mut().zip(bytes) {
            let size = bytes.len() as u64;
            if size == 0 {
                continue;
            }
            if slot.as_ref().is_none_or(|b| b.size() < size) {
                *slot = Some(device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("mou.cloth.collar"),
                    size: size.next_power_of_two(),
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
                changed = true;
            }
            if let Some(buffer) = slot {
                queue.write_buffer(buffer, 0, bytes);
            }
        }
        changed
    }

    /// `None` if the garment has no collar.
    pub fn collars(&self, skin: ClothSkin) -> Option<ClothCollars> {
        if self.head_count == 0 {
            return None;
        }
        let [points, guides, columns, heads] = &self.buffers;
        Some(ClothCollars {
            points: points.clone()?,
            guides: guides.clone()?,
            columns: columns.clone()?,
            heads: heads.clone()?,
            falls: self.falls,
            column_count: self.column_count,
            head_count: self.head_count,
            skin,
        })
    }
}

/// A vertex of a strip: its place on the profile and whether it is on the next column.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct StripVertex {
    profile: [f32; 4],
    next: u32,
}

const STRIP: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x4, 1 => Uint32];

fn strip(rows: impl IntoIterator<Item = [f32; 4]>) -> Vec<StripVertex> {
    rows.into_iter()
        .flat_map(|profile| [1, 0].map(|next| StripVertex { profile, next }))
        .collect()
}

/// The profile of the stand (`vs_band` of `band.wgsl`): up its outer side, over the top, down the inner
/// one. Its ribs are straight.
fn stand_profile() -> Vec<[f32; 4]> {
    // Under the border, so that no light passes between the two.
    const TUCK: f32 = -0.7;
    const ROWS: u8 = 3;
    const ROUND: u8 = 4;
    let share = |k: u8| f32::from(k) / f32::from(ROWS);
    let mut rows = vec![[0.0, TUCK, 0.0, 0.0], [0.0, TUCK, 1.0, 0.0]];
    rows.extend((0..ROWS).map(|k| [share(k), 0.0, 1.0, 0.0]));
    rows.extend((0..=ROUND).map(|k| {
        let quarters = 2.0 * f32::from(k) / f32::from(ROUND);
        let (sin, cos) = (quarters * FRAC_PI_2).sin_cos();
        [1.0, 0.5 * sin - 0.5, 0.5 + 0.5 * cos, quarters]
    }));
    rows.extend((0..ROWS).rev().map(|k| [share(k), 0.0, 0.0, 2.0]));
    rows.push([0.0, TUCK, 0.0, 2.0]);
    rows
}

/// The profile of the fall (`vs_fall`): over the turn, down the outer side, round the edge, up the
/// under side.
fn fall_profile() -> Vec<[f32; 4]> {
    const TURN: u8 = 10;
    const DOWN: u8 = 14;
    const EDGE: u8 = 4;
    const UNDER: u8 = 7;
    let part = |k: u8, of: u8| f32::from(k) / f32::from(of);
    let mut rows: Vec<[f32; 4]> = (0..TURN).map(|k| [part(k, TURN), 0.0, 0.0, 0.0]).collect();
    rows.extend((0..=DOWN).map(|k| [1.0 + part(k, DOWN), 0.0, 0.0, 0.0]));
    rows.extend((1..=EDGE).map(|k| [2.0, PI * part(k, EDGE), 0.0, 0.0]));
    rows.extend(
        (0..UNDER)
            .rev()
            .map(|k| [1.0 + part(k, UNDER), PI, 0.0, 0.0]),
    );
    rows
}

/// The pipelines of the collars.
pub(crate) struct CollarPass {
    /// The stand and the fall, each with its strip.
    strips: [(wgpu::RenderPipeline, wgpu::Buffer, u32); 2],
    button: wgpu::RenderPipeline,
    disc: wgpu::Buffer,
    disc_count: u32,
    layout: wgpu::BindGroupLayout,
    /// What the shader reads of the garment given last, if it has a collar.
    garment: Option<wgpu::BindGroup>,
}

/// The module of the pass: the cloth's, the button of the waistband and what is here.
const SOURCE: &str = concat!(
    include_str!("shaders/cloth.wgsl"),
    "\n",
    include_str!("shaders/skin.wgsl"),
    "\n",
    include_str!("shaders/band.wgsl"),
    "\n",
    include_str!("shaders/collar.wgsl")
);

/// The storage buffers of group 2, by binding: the positions, the normals, then those of
/// [`ClothCollars`].
const STORAGE: [u64; 6] = [16, 16, COLUMN, POINT, GUIDE, HEAD];

fn layout_entries() -> Vec<wgpu::BindGroupLayoutEntry> {
    let storage = |(binding, size): (u32, u64)| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: wgpu::BufferSize::new(size),
        },
        count: None,
    };
    (0..)
        .zip(STORAGE)
        .map(storage)
        .chain(skin_layout())
        .collect()
}

impl CollarPass {
    /// `globals` is group 0, `cloth` the uniform of the cloth pass, group 1.
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        globals: &wgpu::BindGroupLayout,
        cloth: &wgpu::BindGroupLayout,
        color_format: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mou.collar"),
            entries: &layout_entries(),
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mou.collar"),
            source: wgpu::ShaderSource::Wgsl(SOURCE.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mou.collar"),
            bind_group_layouts: &[Some(globals), Some(cloth), Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |[vertex, fragment]: [&str; 2], topology, buffer| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("mou.collar"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(buffer)],
                },
                primitive: wgpu::PrimitiveState {
                    topology,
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
                    entry_point: Some(fragment),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: color_format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let count = |n: usize| u32::try_from(n).expect("a few hundred vertices");
        let filled = |bytes: &[u8]| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("mou.collar.shape"),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let strips = [("vs_stand", stand_profile()), ("vs_fall", fall_profile())];
        let strips = strips.map(|(vertex, rows)| {
            let strip = strip(rows);
            let layout = wgpu::VertexBufferLayout {
                array_stride: size_of::<StripVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &STRIP,
            };
            (
                pipeline(
                    [vertex, "fs_collar"],
                    wgpu::PrimitiveTopology::TriangleStrip,
                    layout,
                ),
                filled(bytemuck::cast_slice(&strip)),
                count(strip.len()),
            )
        });
        let disc = disc();
        let button = pipeline(
            ["vs_collar_button", "fs_button"],
            wgpu::PrimitiveTopology::TriangleList,
            wgpu::VertexBufferLayout {
                array_stride: size_of::<DiscVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &DISC,
            },
        );
        Self {
            strips,
            button,
            disc: filled(bytemuck::cast_slice(&disc)),
            disc_count: count(disc.len()),
            layout,
            garment: None,
        }
    }

    /// The garment changed: outside the frame.
    pub(crate) fn set(&mut self, device: &wgpu::Device, cloth: Option<&ClothBuffers>) {
        let garment = cloth.and_then(|c| Some((c, c.collars.as_ref()?)));
        self.garment = garment.map(|(c, collars)| {
            let buffers = [
                &c.positions,
                &c.normals,
                &collars.columns,
                &collars.points,
                &collars.guides,
                &collars.heads,
            ];
            let storage = (0..).zip(buffers).map(|(binding, b)| wgpu::BindGroupEntry {
                binding,
                resource: b.as_entire_binding(),
            });
            let entries: Vec<_> = storage.chain(collars.skin.entries()).collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("mou.collar"),
                layout: &self.layout,
                entries: &entries,
            })
        });
    }

    /// Draws the collars; expects groups 0 and 1 of the cloth pass bound.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, collars: &ClothCollars) {
        let Some(garment) = &self.garment else {
            return;
        };
        pass.set_bind_group(2, garment, &[]);
        let ranges = [0..collars.falls, collars.falls..collars.column_count];
        for ((pipeline, strip, count), columns) in self.strips.iter().zip(ranges) {
            pass.set_pipeline(pipeline);
            pass.set_vertex_buffer(0, strip.slice(..));
            pass.draw(0..*count, columns);
        }
        pass.set_pipeline(&self.button);
        pass.set_vertex_buffer(0, self.disc.slice(..));
        pass.draw(0..self.disc_count, 0..collars.head_count);
    }
}
