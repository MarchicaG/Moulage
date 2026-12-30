//! Body pass: an opaque indexed mesh with per-vertex normals, lit by `body.wgsl` (D25), and
//! the translucent shell of the ease around it (M4-T33).

use glam::Vec3A;

use crate::scene_targets::DEPTH_FORMAT;

/// Bytes per vertex in a position buffer: `xyz` plus one free `f32` (a [`Vec3A`]).
pub const POSITION_STRIDE: u64 = 16;

/// Usages a position buffer must have: drawn as vertices, written by compute (the
/// simulation, D4) and by the queue.
pub const POSITION_BUFFER_USAGES: wgpu::BufferUsages = wgpu::BufferUsages::VERTEX
    .union(wgpu::BufferUsages::STORAGE)
    .union(wgpu::BufferUsages::COPY_DST);

/// Bytes per vertex in the body normal buffer: `xyz` plus one free `f32`, like positions.
pub const NORMAL_STRIDE: u64 = 16;

/// Usages of the body normal buffer: drawn as vertices, rewritten when the measures change.
pub const NORMAL_BUFFER_USAGES: wgpu::BufferUsages =
    wgpu::BufferUsages::VERTEX.union(wgpu::BufferUsages::COPY_DST);

/// Usages of the body index buffer.
pub const INDEX_BUFFER_USAGES: wgpu::BufferUsages =
    wgpu::BufferUsages::INDEX.union(wgpu::BufferUsages::COPY_DST);

/// GPU buffers of the body mesh, owned by the caller and drawn by the renderer.
///
/// `positions` has stride [`POSITION_STRIDE`] and at least [`POSITION_BUFFER_USAGES`]
/// (the simulation can write it, D4); `normals` has stride [`NORMAL_STRIDE`]; `indices`
/// holds `index_count` `u32` indices, three per counter-clockwise triangle (D15).
/// Cloning clones the handles, not the data.
#[derive(Clone, Debug)]
pub struct BodyBuffers {
    pub positions: wgpu::Buffer,
    pub normals: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub index_count: u32,
}

impl BodyBuffers {
    /// Zero-filled buffers with the right usages for `vertex_count` vertices and
    /// `index_count` indices, to be filled with `queue.write_buffer`.
    pub fn create(device: &wgpu::Device, vertex_count: u32, index_count: u32) -> Self {
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                // A zero-sized buffer cannot be bound: keep at least one element.
                size: u64::max(size, 16),
                usage,
                mapped_at_creation: false,
            })
        };
        let vertices = u64::from(vertex_count);
        Self {
            positions: buffer(
                "mou.body.positions",
                vertices * POSITION_STRIDE,
                POSITION_BUFFER_USAGES,
            ),
            normals: buffer(
                "mou.body.normals",
                vertices * NORMAL_STRIDE,
                NORMAL_BUFFER_USAGES,
            ),
            indices: buffer(
                "mou.body.indices",
                u64::from(index_count) * 4,
                INDEX_BUFFER_USAGES,
            ),
            index_count,
        }
    }

    /// Buffers holding `positions`, `normals` (one per vertex) and `indices`: the body
    /// uploaded once, at load. Later shapes go through [`BodyBuffers::write_vertices`].
    ///
    /// # Panics
    ///
    /// If `normals` and `positions` differ in length or a count does not fit in `u32`.
    pub fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        positions: &[Vec3A],
        normals: &[Vec3A],
        indices: &[u32],
    ) -> Self {
        let vertex_count = u32::try_from(positions.len()).expect("vertex count fits in u32");
        let index_count = u32::try_from(indices.len()).expect("index count fits in u32");
        let body = Self::create(device, vertex_count, index_count);
        body.write_vertices(queue, positions, normals);
        queue.write_buffer(&body.indices, 0, bytemuck::cast_slice(indices));
        body
    }

    /// Rewrites positions and normals in place (`queue.write_buffer`), from vertex 0.
    ///
    /// # Panics
    ///
    /// If `normals` and `positions` differ in length or do not fit in the buffers.
    pub fn write_vertices(&self, queue: &wgpu::Queue, positions: &[Vec3A], normals: &[Vec3A]) {
        assert_eq!(positions.len(), normals.len(), "one normal per position");
        let bytes = (positions.len() as u64) * POSITION_STRIDE;
        assert!(
            bytes <= self.positions.size() && bytes <= self.normals.size(),
            "{} vertices do not fit in the body buffers",
            positions.len()
        );
        // `Vec3A` is 16 bytes: the stride of both buffers. The fourth lane is not read.
        queue.write_buffer(&self.positions, 0, bytemuck::cast_slice(positions));
        queue.write_buffer(&self.normals, 0, bytemuck::cast_slice(normals));
    }

    /// # Panics
    ///
    /// If a buffer lacks its draw usage or `indices` is too small for `index_count`.
    fn validate(&self) {
        assert!(
            self.positions.usage().contains(wgpu::BufferUsages::VERTEX),
            "body positions must have VERTEX usage"
        );
        assert!(
            self.normals.usage().contains(wgpu::BufferUsages::VERTEX),
            "body normals must have VERTEX usage"
        );
        assert!(
            self.indices.usage().contains(wgpu::BufferUsages::INDEX),
            "body indices must have INDEX usage"
        );
        assert!(
            u64::from(self.index_count) * 4 <= self.indices.size(),
            "body index buffer too small for {} indices",
            self.index_count
        );
    }
}

const _: () = assert!(size_of::<Vec3A>() as u64 == POSITION_STRIDE);
const _: () = assert!(NORMAL_STRIDE == POSITION_STRIDE);

pub(crate) struct BodyPass {
    pipeline: wgpu::RenderPipeline,
    /// The ease shell (M4-T33): front faces only, translucent, writing depth.
    shell_pipeline: wgpu::RenderPipeline,
    body: Option<BodyBuffers>,
    shell: Option<BodyBuffers>,
}

/// The pipelines of the body pass differ in these.
struct Variant {
    label: &'static str,
    fragment: &'static str,
    cull_mode: Option<wgpu::Face>,
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    color_format: wgpu::TextureFormat,
    samples: u32,
    variant: &Variant,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(variant.label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: POSITION_STRIDE,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: NORMAL_STRIDE,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![1 => Float32x3],
                }),
            ],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: variant.cull_mode,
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
            module: shader,
            entry_point: Some(variant.fragment),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl BodyPass {
    pub(crate) fn new(
        device: &wgpu::Device,
        layout: &wgpu::PipelineLayout,
        color_format: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/body.wgsl"));
        let build = |variant| pipeline(device, layout, &shader, color_format, samples, variant);
        Self {
            // No culling: the body has open borders (eye sockets, cut boundaries) through
            // which back faces show; the shader lights them from their side.
            pipeline: build(&Variant {
                label: "mou.body",
                fragment: "fs_main",
                cull_mode: None,
            }),
            // Front faces only: one translucent layer, the nearest. It writes depth, so that
            // what lies on the working surface behind it (a line on the back) stays hidden
            // where the opaque body, inside the shell, does not reach.
            shell_pipeline: build(&Variant {
                label: "mou.body.shell",
                fragment: "fs_shell",
                cull_mode: Some(wgpu::Face::Back),
            }),
            body: None,
            shell: None,
        }
    }

    pub(crate) fn set(&mut self, body: Option<BodyBuffers>) {
        if let Some(body) = &body {
            body.validate();
        }
        self.body = body;
    }

    pub(crate) fn set_shell(&mut self, shell: Option<BodyBuffers>) {
        if let Some(shell) = &shell {
            shell.validate();
        }
        self.shell = shell;
    }

    pub(crate) fn shell(&self) -> Option<&BodyBuffers> {
        self.shell.as_ref()
    }

    /// Draws the body; expects the globals bind group at group 0.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        draw_mesh(pass, &self.pipeline, self.body.as_ref());
    }

    /// Draws the ease shell, if one is set; after the body, before what lies on the working
    /// surface. Expects the globals bind group at group 0.
    pub(crate) fn draw_shell(&self, pass: &mut wgpu::RenderPass<'_>) {
        draw_mesh(pass, &self.shell_pipeline, self.shell.as_ref());
    }
}

fn draw_mesh(
    pass: &mut wgpu::RenderPass<'_>,
    pipeline: &wgpu::RenderPipeline,
    mesh: Option<&BodyBuffers>,
) {
    let Some(mesh) = mesh else {
        return;
    };
    if mesh.index_count == 0 {
        return;
    }
    pass.set_pipeline(pipeline);
    pass.set_vertex_buffer(0, mesh.positions.slice(..));
    pass.set_vertex_buffer(1, mesh.normals.slice(..));
    pass.set_index_buffer(
        mesh.indices.slice(..u64::from(mesh.index_count) * 4),
        wgpu::IndexFormat::Uint32,
    );
    pass.draw_indexed(0..mesh.index_count, 0, 0..1);
}
