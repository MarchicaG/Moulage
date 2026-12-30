//! The buttoned centres of the garment as worn (M8): the buttons, the buttonholes and the edge of
//! the lap that is above, drawn by `buttons.wgsl` in the light and the stitches of `cloth.wgsl`.
//!
//! | Buffer | Stride | Content per element |
//! | --- | --- | --- |
//! | `buttons` | 48 | [`ClothButton`], one instance each |
//! | `vertices` | 64 | [`RibbonVertex`]: the buttonholes, the edges and the topstitching of a fly, small strips of cloth |
//! | `indices` | 4 | three vertices of those per triangle |
//!
//! Every element says which vertices of the garment it lies between; the vertex shader reads where
//! those are, and which way they look, from the buffers of the solver, and lays the strips on the
//! same curved patches as the cloth (`smooth_on` of `cloth_smooth.wgsl`, D204). Nothing of where a button is
//! ever passes through the CPU, and nothing is written while the garment moves.

use crate::band::{ClothSkin, DISC, DiscVertex, disc, skin_layout};
use crate::cloth::{ClothAround, ClothBuffers, SMOOTH_ELEMENTS};
use crate::scene_targets::DEPTH_FORMAT;

/// A button, 48 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ClothButton {
    /// Two vertices of the centre on one half, the upper first, and the two sewn to them.
    pub at: [u32; 4],
    /// How much of each: together 1.
    pub share: [f32; 4],
    pub size_mm: f32,
    pub pad: [f32; 3],
}

/// A vertex of a buttonhole, of the edge of a lap or of a topstitching, 64 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct RibbonVertex {
    /// The triangle of the garment it lies on, and the piece.
    pub at: [u32; 3],
    pub piece: u32,
    /// How much of each corner; how far off the cloth as it is drawn, mm.
    pub share: [f32; 3],
    pub lift_mm: f32,
    /// The place on the flat piece, mm: the weave.
    pub rest: [f32; 2],
    /// On an edge, how far from it and along it; on a buttonhole, along and across from its
    /// middle; on a topstitching, how far from it, with a sign, and along it, mm.
    pub on: [f32; 2],
    /// Half the length of the buttonhole, mm; 0 on an edge, below 0 on a topstitching.
    pub half_mm: f32,
    pub pad: [f32; 3],
}

const BUTTON_STRIDE: u64 = 48;
const RIBBON_STRIDE: u64 = 64;
const _: () = assert!(size_of::<ClothButton>() as u64 == BUTTON_STRIDE);
const _: () = assert!(size_of::<RibbonVertex>() as u64 == RIBBON_STRIDE);

const BUTTON: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![2 => Uint32x4, 3 => Float32x4, 4 => Float32];
const RIBBON: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Uint32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32];

/// The buttons of a garment, as the renderer is given them.
#[derive(Clone, Debug)]
pub struct ClothButtons {
    /// `None` without any: a fly has only its ribbon.
    pub buttons: Option<wgpu::Buffer>,
    pub button_count: u32,
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub index_count: u32,
}

/// The buffers of the buttons of a garment. Their capacity only grows.
#[derive(Debug, Default)]
pub struct ClothButtonBuffer {
    buttons: Option<wgpu::Buffer>,
    vertices: Option<wgpu::Buffer>,
    indices: Option<wgpu::Buffer>,
    button_count: u32,
    index_count: u32,
    bytes: Vec<u8>,
}

impl ClothButtonBuffer {
    /// Writes the buttons (none: nothing is drawn), outside the frame. Whether the renderer
    /// must be given the garment again.
    ///
    /// # Panics
    ///
    /// If a count does not fit in `u32`.
    pub fn write(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        buttons: impl ExactSizeIterator<Item = ClothButton>,
        vertices: impl ExactSizeIterator<Item = RibbonVertex>,
        indices: &[u32],
    ) -> bool {
        let count = |n: usize| u32::try_from(n).expect("a few thousand");
        let counts = [count(buttons.len()), count(indices.len())];
        let mut changed = counts != [self.button_count, self.index_count];
        [self.button_count, self.index_count] = counts;
        let mut put = |slot: &mut Option<wgpu::Buffer>, bytes: &[u8], usage| {
            let size = bytes.len() as u64;
            if size == 0 {
                return;
            }
            if slot.as_ref().is_none_or(|b| b.size() < size) {
                *slot = Some(device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("mou.cloth.buttons"),
                    size: size.next_power_of_two(),
                    usage: usage | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
                changed = true;
            }
            if let Some(buffer) = slot {
                queue.write_buffer(buffer, 0, bytes);
            }
        };
        let (vertex, index) = (wgpu::BufferUsages::VERTEX, wgpu::BufferUsages::INDEX);
        self.bytes.clear();
        for b in buttons {
            self.bytes.extend_from_slice(bytemuck::bytes_of(&b));
        }
        put(&mut self.buttons, &self.bytes, vertex);
        self.bytes.clear();
        for v in vertices {
            self.bytes.extend_from_slice(bytemuck::bytes_of(&v));
        }
        put(&mut self.vertices, &self.bytes, vertex);
        put(&mut self.indices, bytemuck::cast_slice(indices), index);
        changed
    }

    /// `None` if the garment has no buttons and no topstitching.
    pub fn buttons(&self) -> Option<ClothButtons> {
        if self.index_count == 0 {
            return None;
        }
        Some(ClothButtons {
            buttons: self.buttons.clone(),
            button_count: self.button_count,
            vertices: self.vertices.clone()?,
            indices: self.indices.clone()?,
            index_count: self.index_count,
        })
    }
}

/// The module of the pass: the cloth's and its patches, the button of the waistband and what is
/// here.
const SOURCE: &str = concat!(
    include_str!("shaders/cloth.wgsl"),
    "\n",
    include_str!("shaders/skin.wgsl"),
    "\n",
    include_str!("shaders/cloth_smooth.wgsl"),
    "\n",
    include_str!("shaders/band.wgsl"),
    "\n",
    include_str!("shaders/buttons.wgsl")
);

/// The bindings of group 2, of those of `cloth_smooth.wgsl`: the positions, the normals, the trim
/// and the neighbours on the lattice. Four storage buffers, of the eight a stage may have. After
/// them the field of the skin.
const BINDINGS: [u32; 4] = [0, 1, 3, 5];

fn layout_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: wgpu::BufferSize::new(SMOOTH_ELEMENTS[binding as usize]),
        },
        count: None,
    }
}

/// The pipelines of the buttons.
pub(crate) struct ButtonPass {
    ribbon: wgpu::RenderPipeline,
    button: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    disc: wgpu::Buffer,
    disc_count: u32,
    /// The neighbours of a garment without: one element, which `smooth_on` takes for none.
    no_around: wgpu::Buffer,
    /// Where the garment given last is, if it has buttons.
    garment: Option<wgpu::BindGroup>,
}

impl ButtonPass {
    /// `globals` is group 0, `cloth` the uniform of the cloth pass, group 1.
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        globals: &wgpu::BindGroupLayout,
        cloth: &wgpu::BindGroupLayout,
        color_format: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        let mut entries = BINDINGS.map(layout_entry).to_vec();
        entries.extend(skin_layout());
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mou.buttons"),
            entries: &entries,
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mou.buttons"),
            source: wgpu::ShaderSource::Wgsl(SOURCE.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mou.buttons"),
            bind_group_layouts: &[Some(globals), Some(cloth), Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |[vertex, fragment]: [&str; 2], buffers: &[_]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("mou.buttons"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers,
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
        let buffer = |array_stride, step_mode, attributes| {
            Some(wgpu::VertexBufferLayout {
                array_stride,
                step_mode,
                attributes,
            })
        };
        let each = wgpu::VertexStepMode::Vertex;
        let ribbon = pipeline(
            ["vs_ribbon", "fs_ribbon"],
            &[buffer(RIBBON_STRIDE, each, &RIBBON)],
        );
        let button = pipeline(
            ["vs_worn_button", "fs_button"],
            &[
                buffer(size_of::<DiscVertex>() as u64, each, &DISC),
                buffer(BUTTON_STRIDE, wgpu::VertexStepMode::Instance, &BUTTON),
            ],
        );
        let shape = disc();
        let bytes: &[u8] = bytemuck::cast_slice(&shape);
        let disc = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mou.buttons.shape"),
            size: bytes.len() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&disc, 0, bytes);
        let no_around = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mou.buttons.no_around"),
            size: size_of::<ClothAround>() as u64,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        Self {
            ribbon,
            button,
            layout,
            disc,
            disc_count: u32::try_from(shape.len()).expect("a few hundred vertices"),
            no_around,
            garment: None,
        }
    }

    /// The garment changed: outside the frame. `no_skin` for one without the field.
    pub(crate) fn set(
        &mut self,
        device: &wgpu::Device,
        cloth: Option<&ClothBuffers>,
        no_skin: &ClothSkin,
    ) {
        self.garment = cloth.filter(|c| c.buttons.is_some()).map(|c| {
            let around = c.around.as_ref().unwrap_or(&self.no_around);
            let buffers = [&c.positions, &c.normals, &c.trim, around];
            let mut entries: Vec<_> = BINDINGS
                .into_iter()
                .zip(buffers)
                .map(|(binding, buffer)| wgpu::BindGroupEntry {
                    binding,
                    resource: buffer.as_entire_binding(),
                })
                .collect();
            entries.extend(c.skin.as_ref().unwrap_or(no_skin).entries());
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("mou.buttons"),
                layout: &self.layout,
                entries: &entries,
            })
        });
    }

    /// Draws the buttons; expects groups 0 and 1 of the cloth pass bound.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, buttons: &ClothButtons) {
        let Some(garment) = &self.garment else {
            return;
        };
        pass.set_pipeline(&self.ribbon);
        pass.set_bind_group(2, garment, &[]);
        pass.set_vertex_buffer(0, buttons.vertices.slice(..));
        pass.set_index_buffer(
            buttons.indices.slice(..u64::from(buttons.index_count) * 4),
            wgpu::IndexFormat::Uint32,
        );
        pass.draw_indexed(0..buttons.index_count, 0, 0..1);
        let Some(each) = buttons
            .buttons
            .as_ref()
            .filter(|_| buttons.button_count > 0)
        else {
            return;
        };
        pass.set_pipeline(&self.button);
        pass.set_vertex_buffer(0, self.disc.slice(..));
        pass.set_vertex_buffer(1, each.slice(..));
        pass.draw(0..self.disc_count, 0..buttons.button_count);
    }
}
