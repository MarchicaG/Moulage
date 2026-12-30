//! Where a frame is drawn: a presentable surface or an offscreen texture.
//!
//! Both hand out an sRGB view (D6), so the renderer follows the same path for each.

use crate::gpu::{Gpu, GpuError};
use crate::offscreen::OffscreenTarget;
use crate::renderer::PhysicalSize;

/// Consecutive acquires failing with a validation error after which the surface counts as
/// lost: about one second at 60 Hz. A stable validation error would otherwise warn on every
/// frame with a frozen canvas and nothing shown to the user.
pub const SURFACE_VALIDATION_LIMIT: u32 = 60;

/// The destination of the frame loop.
pub enum FrameTarget {
    Surface(SurfacePresenter),
    Offscreen(OffscreenTarget),
}

/// One acquired frame: the view to draw into and, for a surface, the texture to present.
pub struct AcquiredFrame {
    view: wgpu::TextureView,
    surface_texture: Option<wgpu::SurfaceTexture>,
}

impl AcquiredFrame {
    /// sRGB view to pass to [`FrameCx::target`](crate::FrameCx::target).
    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }
}

impl FrameTarget {
    /// Format of the sRGB view handed out by [`acquire`](Self::acquire).
    pub fn format(&self) -> wgpu::TextureFormat {
        match self {
            Self::Surface(s) => s.view_format,
            Self::Offscreen(o) => o.format(),
        }
    }

    pub fn resize(&mut self, gpu: &Gpu, size: PhysicalSize) {
        match self {
            Self::Surface(s) => s.resize(gpu, size),
            Self::Offscreen(o) => o.resize(gpu, size),
        }
    }

    /// The view for this frame, or `None` when the frame must be skipped
    /// (zero-sized, occluded, timed out, just reconfigured or lost surface).
    pub fn acquire(&mut self, gpu: &Gpu) -> Option<AcquiredFrame> {
        match self {
            Self::Surface(s) => s.acquire(gpu),
            Self::Offscreen(o) => o.take_skip().then(|| AcquiredFrame {
                view: o.view().clone(),
                surface_texture: None,
            }),
        }
    }

    /// The surface was lost and cannot draw any more: it has to be created again from its
    /// window or canvas (wgpu 30, `CurrentSurfaceTexture::Lost`), or every acquire failed
    /// validation [`SURFACE_VALIDATION_LIMIT`] times in a row. The app reports it and the page
    /// is reloaded. Never true for an offscreen target.
    pub fn is_lost(&self) -> bool {
        match self {
            Self::Surface(s) => s.lost,
            Self::Offscreen(_) => false,
        }
    }

    /// Presents a surface frame; call after the submit that drew into it.
    /// Offscreen frames are simply released.
    pub fn present(&mut self, gpu: &Gpu, frame: AcquiredFrame) {
        let AcquiredFrame {
            view,
            surface_texture,
        } = frame;
        drop(view);
        if let Some(texture) = surface_texture {
            gpu.queue.present(texture);
        }
        if let Self::Surface(s) = self
            && s.reconfigure
        {
            s.configure(gpu);
        }
    }
}

/// A configured window or canvas surface: `Fifo`, opaque alpha, sRGB view.
pub struct SurfacePresenter {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    view_format: wgpu::TextureFormat,
    /// The last acquire reported `Suboptimal`: reconfigure after presenting.
    reconfigure: bool,
    /// The last acquire reported `Lost`, or [`SURFACE_VALIDATION_LIMIT`] validation errors in
    /// a row: only a new surface can draw again.
    lost: bool,
    validation: ValidationStreak,
}

/// Validation errors of `get_current_texture` since the last successful acquire.
#[derive(Clone, Copy, Debug, Default)]
struct ValidationStreak(u32);

impl ValidationStreak {
    /// Counts one more error; `true` once [`SURFACE_VALIDATION_LIMIT`] is reached.
    fn record(&mut self) -> bool {
        self.0 = self.0.saturating_add(1);
        self.0 >= SURFACE_VALIDATION_LIMIT
    }

    /// A texture was acquired: the error is gone.
    fn reset(&mut self) {
        self.0 = 0;
    }
}

impl SurfacePresenter {
    /// Configures `surface` with its preferred format and an sRGB view of it (D6).
    /// A zero `size` leaves the surface unconfigured until a non-zero [`resize`](FrameTarget::resize).
    ///
    /// # Errors
    ///
    /// [`GpuError::SurfaceUnsupported`] if the adapter of `gpu` cannot present to `surface`
    /// (create the [`Gpu`] with `compatible_surface` to avoid it).
    pub fn new(
        gpu: &Gpu,
        surface: wgpu::Surface<'static>,
        size: PhysicalSize,
    ) -> Result<Self, GpuError> {
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = *caps.formats.first().ok_or(GpuError::SurfaceUnsupported)?;
        let view_format = format.add_srgb_suffix();
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            tracing::warn!(modes = ?caps.alpha_modes, "surface has no opaque alpha mode");
            caps.alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto)
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size.width,
            height: size.height,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: if view_format == format {
                Vec::new()
            } else {
                vec![view_format]
            },
        };
        tracing::info!(?format, ?view_format, ?alpha_mode, "surface format");
        let mut presenter = Self {
            surface,
            config,
            view_format,
            reconfigure: false,
            lost: false,
            validation: ValidationStreak::default(),
        };
        presenter.configure(gpu);
        Ok(presenter)
    }

    pub fn size(&self) -> PhysicalSize {
        PhysicalSize::new(self.config.width, self.config.height)
    }

    fn resize(&mut self, gpu: &Gpu, size: PhysicalSize) {
        if size != self.size() {
            self.config.width = size.width;
            self.config.height = size.height;
            self.configure(gpu);
        }
    }

    fn configure(&mut self, gpu: &Gpu) {
        self.reconfigure = false;
        if !self.size().is_empty() {
            self.surface.configure(&gpu.device, &self.config);
        }
    }

    fn acquire(&mut self, gpu: &Gpu) -> Option<AcquiredFrame> {
        if self.lost || self.size().is_empty() {
            return None;
        }
        if self.reconfigure {
            self.configure(gpu);
        }
        let texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => t,
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                self.reconfigure = true;
                t
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.configure(gpu);
                return None;
            }
            // wgpu 30: a lost surface must be recreated from its window or canvas, which the
            // presenter does not own; configuring it again is not enough. On the web this is
            // also what a failed `configure` or a throwing `getCurrentTexture` turn into.
            wgpu::CurrentSurfaceTexture::Lost => {
                tracing::error!("surface lost");
                self.lost = true;
                return None;
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return None;
            }
            // Usually transient; one that persists is treated as a lost surface, which the
            // app reports to the UI (`gpuStatus`). Other skipped acquires (timeout, occluded,
            // outdated) neither count nor reset: only a texture proves the error is gone.
            wgpu::CurrentSurfaceTexture::Validation => {
                if self.validation.record() {
                    tracing::error!(
                        limit = SURFACE_VALIDATION_LIMIT,
                        "surface acquire keeps failing validation: surface lost"
                    );
                    self.lost = true;
                } else {
                    tracing::warn!("surface texture acquire raised a validation error");
                }
                return None;
            }
        };
        self.validation.reset();
        let view = texture.texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("mou.surface.view"),
            format: Some(self.view_format),
            ..Default::default()
        });
        Some(AcquiredFrame {
            view,
            surface_texture: Some(texture),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persistent_validation_errors_reach_the_limit() {
        let mut streak = ValidationStreak::default();
        for i in 1..SURFACE_VALIDATION_LIMIT {
            assert!(!streak.record(), "error {i} is below the limit");
        }
        assert!(streak.record(), "the limit loses the surface");
        assert!(streak.record(), "and stays reached");
    }

    #[test]
    fn an_acquired_texture_resets_the_count() {
        let mut streak = ValidationStreak::default();
        for _ in 1..SURFACE_VALIDATION_LIMIT {
            assert!(!streak.record());
        }
        streak.reset();
        for i in 1..SURFACE_VALIDATION_LIMIT {
            assert!(!streak.record(), "error {i} after the reset");
        }
        assert!(streak.record());
    }
}
