//! Pieces pass: pattern pieces lying on the body, drawn by `pieces.wgsl` after the body and
//! before the lines, translucent (M2-T08).

use glam::Vec3A;

use crate::body::{INDEX_BUFFER_USAGES, NORMAL_STRIDE, POSITION_BUFFER_USAGES, POSITION_STRIDE};
use crate::scene_targets::DEPTH_FORMAT;

/// Bytes per vertex in a piece colour buffer: one RGBA8 (`Unorm8x4`).
pub const PIECE_COLOR_STRIDE: u64 = 4;

/// Usages of the piece normal and colour buffers: drawn as vertices, rewritten when the
/// pieces change.
pub const PIECE_ATTRIBUTE_USAGES: wgpu::BufferUsages =
    wgpu::BufferUsages::VERTEX.union(wgpu::BufferUsages::COPY_DST);

/// GPU buffers of the piece triangles, owned by the caller and drawn by the renderer.
///
/// One vertex stream for all pieces: `positions` (stride [`POSITION_STRIDE`], world mm),
/// `normals` (stride [`NORMAL_STRIDE`]), `colors` (stride [`PIECE_COLOR_STRIDE`], linear
/// RGB with straight alpha, `[u8; 4]` per vertex: the shader premultiplies). `indices`
/// holds `index_count` `u32` indices, three per triangle; the winding does not matter (both
/// sides are lit). The buffers may be larger than needed, so they can grow by doubling and
/// be rewritten in place. Cloning clones the handles, not the data.
#[derive(Clone, Debug)]
pub struct PieceBuffers {
    pub positions: wgpu::Buffer,
    pub normals: wgpu::Buffer,
    pub colors: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub index_count: u32,
}

impl PieceBuffers {
    /// Zero-filled buffers for up to `vertex_capacity` vertices and `index_capacity`
    /// indices, with `index_count` 0: fill them with [`PieceBuffers::write`].
    pub fn create(device: &wgpu::Device, vertex_capacity: u32, index_capacity: u32) -> Self {
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                // A zero-sized buffer cannot be bound: keep at least one element.
                size: u64::max(size, 16),
                usage,
                mapped_at_creation: false,
            })
        };
        let vertices = u64::from(vertex_capacity);
        Self {
            positions: buffer(
                "mou.pieces.positions",
                vertices * POSITION_STRIDE,
                POSITION_BUFFER_USAGES,
            ),
            normals: buffer(
                "mou.pieces.normals",
                vertices * NORMAL_STRIDE,
                PIECE_ATTRIBUTE_USAGES,
            ),
            colors: buffer(
                "mou.pieces.colors",
                vertices * PIECE_COLOR_STRIDE,
                PIECE_ATTRIBUTE_USAGES,
            ),
            indices: buffer(
                "mou.pieces.indices",
                u64::from(index_capacity) * 4,
                INDEX_BUFFER_USAGES,
            ),
            index_count: 0,
        }
    }

    /// Exactly sized buffers holding the given vertices and indices.
    ///
    /// # Panics
    ///
    /// As [`PieceBuffers::write`], or if a count does not fit in `u32`.
    pub fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        positions: &[Vec3A],
        normals: &[Vec3A],
        colors: &[[u8; 4]],
        indices: &[u32],
    ) -> Self {
        let vertices = u32::try_from(positions.len()).expect("vertex count fits in u32");
        let index_count = u32::try_from(indices.len()).expect("index count fits in u32");
        let mut pieces = Self::create(device, vertices, index_count);
        pieces.write(queue, positions, normals, colors, indices);
        pieces
    }

    /// Rewrites the buffers in place from vertex and index 0 (`queue.write_buffer`) and sets
    /// `index_count` to `indices.len()`. The renderer holds its own copy of `index_count`:
    /// pass the buffers again to `Renderer::set_pieces` when the count changes.
    ///
    /// # Panics
    ///
    /// If `normals` or `colors` differ in length from `positions`, or the data does not fit
    /// in the buffers.
    pub fn write(
        &mut self,
        queue: &wgpu::Queue,
        positions: &[Vec3A],
        normals: &[Vec3A],
        colors: &[[u8; 4]],
        indices: &[u32],
    ) {
        assert_eq!(positions.len(), normals.len(), "one normal per position");
        assert_eq!(positions.len(), colors.len(), "one colour per position");
        let vertices = positions.len() as u64;
        assert!(
            vertices * POSITION_STRIDE <= self.positions.size()
                && vertices * NORMAL_STRIDE <= self.normals.size()
                && vertices * PIECE_COLOR_STRIDE <= self.colors.size(),
            "{vertices} vertices do not fit in the piece buffers"
        );
        assert!(
            (indices.len() as u64) * 4 <= self.indices.size(),
            "{} indices do not fit in the piece index buffer",
            indices.len()
        );
        // `Vec3A` is 16 bytes: the stride of positions and normals. The fourth lane is not read.
        queue.write_buffer(&self.positions, 0, bytemuck::cast_slice(positions));
        queue.write_buffer(&self.normals, 0, bytemuck::cast_slice(normals));
        queue.write_buffer(&self.colors, 0, bytemuck::cast_slice(colors));
        queue.write_buffer(&self.indices, 0, bytemuck::cast_slice(indices));
        self.index_count = u32::try_from(indices.len()).expect("index count fits in u32");
    }

    /// # Panics
    ///
    /// If a buffer lacks its draw usage or `indices` is too small for `index_count`.
    fn validate(&self) {
        for (buffer, name) in [
            (&self.positions, "positions"),
            (&self.normals, "normals"),
            (&self.colors, "colors"),
        ] {
            assert!(
                buffer.usage().contains(wgpu::BufferUsages::VERTEX),
                "piece {name} must have VERTEX usage"
            );
        }
        assert!(
            self.indices.usage().contains(wgpu::BufferUsages::INDEX),
            "piece indices must have INDEX usage"
        );
        assert!(
            u64::from(self.index_count) * 4 <= self.indices.size(),
            "piece index buffer too small for {} indices",
            self.index_count
        );
    }
}

const _: () = assert!(size_of::<[u8; 4]>() as u64 == PIECE_COLOR_STRIDE);

pub(crate) struct PiecePass {
    pipeline: wgpu::RenderPipeline,
    /// The same with the opposite front face, for the reflected half (M3-T12): a reflection
    /// turns the screen winding over, and `front_facing` must keep its meaning.
    mirrored: wgpu::RenderPipeline,
    pieces: Option<PieceBuffers>,
}

impl PiecePass {
    pub(crate) fn new(
        device: &wgpu::Device,
        layout: &wgpu::PipelineLayout,
        color_format: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/pieces.wgsl"));
        let pipeline = |label, front_face| {
            Self::pipeline(
                device,
                layout,
                &shader,
                color_format,
                samples,
                label,
                front_face,
            )
        };
        Self {
            pipeline: pipeline("mou.pieces", wgpu::FrontFace::Ccw),
            mirrored: pipeline("mou.pieces.mirrored", wgpu::FrontFace::Cw),
            pieces: None,
        }
    }

    fn pipeline(
        device: &wgpu::Device,
        layout: &wgpu::PipelineLayout,
        shader: &wgpu::ShaderModule,
        color_format: wgpu::TextureFormat,
        samples: u32,
        label: &str,
        front_face: wgpu::FrontFace,
    ) -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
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
                    Some(wgpu::VertexBufferLayout {
                        array_stride: PIECE_COLOR_STRIDE,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![2 => Unorm8x4],
                    }),
                ],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face,
                // Both sides are drawn and lit from their own side (`front_facing`).
                cull_mode: None,
                ..Default::default()
            },
            // Tested against the body, never written: overlapping pieces blend instead of
            // hiding each other, and the lines (full bias) stay on top.
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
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
                entry_point: Some("fs_main"),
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

    pub(crate) fn set(&mut self, pieces: Option<PieceBuffers>) {
        if let Some(pieces) = &pieces {
            pieces.validate();
        }
        self.pieces = pieces;
    }

    /// Binds and draws the pieces; expects the globals bind group at group 0. Returns whether
    /// anything was bound, so that [`redraw_mirrored`](Self::redraw_mirrored) may follow.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) -> bool {
        let Some(pieces) = &self.pieces else {
            return false;
        };
        if pieces.index_count == 0 {
            return false;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, pieces.positions.slice(..));
        pass.set_vertex_buffer(1, pieces.normals.slice(..));
        pass.set_vertex_buffer(2, pieces.colors.slice(..));
        pass.set_index_buffer(
            pieces.indices.slice(..u64::from(pieces.index_count) * 4),
            wgpu::IndexFormat::Uint32,
        );
        pass.draw_indexed(0..pieces.index_count, 0, 0..1);
        true
    }

    /// Draws the reflected half (M3-T12) with the buffers that [`draw`](Self::draw) bound
    /// still bound, and the mirrored globals at group 0: only the pipeline changes.
    pub(crate) fn redraw_mirrored(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(pieces) = &self.pieces {
            pass.set_pipeline(&self.mirrored);
            pass.draw_indexed(0..pieces.index_count, 0, 0..1);
        }
    }
}
