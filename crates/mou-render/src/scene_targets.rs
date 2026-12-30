//! Multisample colour and depth textures of the `main` pass (D25).
//!
//! Owned by the renderer and recreated only on resize. The colour texture is resolved into
//! the view the renderer receives each frame; neither texture is stored after the pass.

use crate::renderer::PhysicalSize;

/// Samples per pixel of the `main` pass: the one multisample count WebGPU guarantees (R5).
pub const MSAA_SAMPLES: u32 = 4;

/// Depth format of the `main` pass: reversed depth, cleared to 0, `GreaterEqual` (D15).
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Samples the `main` pass uses with `color_format` on `adapter`: [`MSAA_SAMPLES`], or 1
/// (with a warning) if the colour or depth format cannot be multisampled that way.
pub(crate) fn sample_count(adapter: &wgpu::Adapter, color_format: wgpu::TextureFormat) -> u32 {
    let supports = |format: wgpu::TextureFormat| {
        adapter
            .get_texture_format_features(format)
            .flags
            .sample_count_supported(MSAA_SAMPLES)
    };
    if supports(color_format) && supports(DEPTH_FORMAT) {
        MSAA_SAMPLES
    } else {
        tracing::warn!(
            ?color_format,
            samples = MSAA_SAMPLES,
            "multisampling not supported for the target format: drawing with 1 sample"
        );
        1
    }
}

/// The textures of one size. `None` sizes hold nothing: a zero-area target draws nothing.
pub(crate) struct SceneTargets {
    color_format: wgpu::TextureFormat,
    samples: u32,
    textures: Option<Textures>,
}

struct Textures {
    /// Multisample colour, resolved into the frame's view; `None` with 1 sample.
    color: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
}

/// Attachments of the `main` pass for one frame.
pub(crate) struct Attachments<'a> {
    pub(crate) color: &'a wgpu::TextureView,
    pub(crate) resolve: Option<&'a wgpu::TextureView>,
    pub(crate) depth: &'a wgpu::TextureView,
}

impl SceneTargets {
    pub(crate) fn new(
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        samples: u32,
        size: PhysicalSize,
    ) -> Self {
        let mut targets = Self {
            color_format,
            samples,
            textures: None,
        };
        targets.resize(device, size);
        targets
    }

    pub(crate) fn samples(&self) -> u32 {
        self.samples
    }

    /// Recreates the textures for `size`; a zero-area size drops them.
    pub(crate) fn resize(&mut self, device: &wgpu::Device, size: PhysicalSize) {
        if size.is_empty() {
            self.textures = None;
            return;
        }
        let texture = |label, format| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size.width,
                        height: size.height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: self.samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        self.textures = Some(Textures {
            color: (self.samples > 1).then(|| texture("mou.main.color", self.color_format)),
            depth: texture("mou.main.depth", DEPTH_FORMAT),
        });
    }

    /// Attachments drawing into `target`, or `None` for a zero-area size.
    pub(crate) fn attachments<'a>(
        &'a self,
        target: &'a wgpu::TextureView,
    ) -> Option<Attachments<'a>> {
        let textures = self.textures.as_ref()?;
        Some(match &textures.color {
            Some(msaa) => Attachments {
                color: msaa,
                resolve: Some(target),
                depth: &textures.depth,
            },
            None => Attachments {
                color: target,
                resolve: None,
                depth: &textures.depth,
            },
        })
    }
}
