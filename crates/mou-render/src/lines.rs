//! Line pass: segments drawn as screen-space capsules by `lines.wgsl` (D25).

use crate::scene_targets::DEPTH_FORMAT;

/// One segment `a`–`b` in world space (mm), `width_px` CSS pixels wide, `color` linear RGB
/// with straight alpha. `a == b` draws a disc (a node). 32 bytes, the instance layout of
/// `lines.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LineInstance {
    pub a: [f32; 3],
    pub width_px: f32,
    pub b: [f32; 3],
    pub color: [u8; 4],
}

const _: () = assert!(size_of::<LineInstance>() == 32);

/// Bytes per [`LineInstance`].
pub const LINE_INSTANCE_SIZE: u64 = size_of::<LineInstance>() as u64;

/// Usages of a line instance buffer: drawn per instance, rewritten when the lines change.
pub const LINE_BUFFER_USAGES: wgpu::BufferUsages =
    wgpu::BufferUsages::VERTEX.union(wgpu::BufferUsages::COPY_DST);

/// Line instances owned by the caller: the first `count` [`LineInstance`]s of `instances`
/// are drawn, in order (later ones blend over earlier ones). The buffer may be larger, so
/// it can grow by doubling and be rewritten in place. Cloning clones the handle.
#[derive(Clone, Debug)]
pub struct LineBuffers {
    pub instances: wgpu::Buffer,
    pub count: u32,
}

impl LineBuffers {
    /// # Panics
    ///
    /// If `instances` lacks `VERTEX` usage or holds fewer than `count` instances.
    fn validate(&self) {
        assert!(
            self.instances.usage().contains(wgpu::BufferUsages::VERTEX),
            "line instances must have VERTEX usage"
        );
        assert!(
            u64::from(self.count) * LINE_INSTANCE_SIZE <= self.instances.size(),
            "line buffer too small for {} instances",
            self.count
        );
    }
}

pub(crate) struct LinePass {
    pipeline: wgpu::RenderPipeline,
    lines: Option<LineBuffers>,
}

impl LinePass {
    pub(crate) fn new(
        device: &wgpu::Device,
        layout: &wgpu::PipelineLayout,
        color_format: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/lines.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("mou.lines"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: &shader,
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
                module: &shader,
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
        });
        Self {
            pipeline,
            lines: None,
        }
    }

    pub(crate) fn set(&mut self, lines: Option<LineBuffers>) {
        if let Some(lines) = &lines {
            lines.validate();
        }
        self.lines = lines;
    }

    /// Binds the pipeline and the instances and draws them from instance `first` on, less the
    /// `last` at the end (none if that leaves none); expects the globals bind group at group
    /// 0. Returns whether anything was bound, so that [`redraw`](Self::redraw) may follow.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, first: u32, last: u32) -> bool {
        let Some(lines) = &self.lines else {
            return false;
        };
        if lines.count == 0 {
            return false;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(
            0,
            lines
                .instances
                .slice(..u64::from(lines.count) * LINE_INSTANCE_SIZE),
        );
        self.redraw(pass, first, last);
        true
    }

    /// Draws again from instance `first` on, less the `last` at the end, with the pipeline and
    /// instances that [`draw`](Self::draw) bound still bound: the other half of the mirror
    /// (M3-T12) costs a draw call and nothing else. The pipeline does not cull, so both halves
    /// share it.
    pub(crate) fn redraw(&self, pass: &mut wgpu::RenderPass<'_>, first: u32, last: u32) {
        if let Some(lines) = &self.lines {
            let end = lines.count.saturating_sub(last);
            if first < end {
                pass.draw(0..6, first..end);
            }
        }
    }
}
