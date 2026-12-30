//! Offscreen render target with pixel readback, for tests and the headless example.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Waker};

use thiserror::Error;

use crate::gpu::Gpu;
use crate::renderer::PhysicalSize;

/// Format of the offscreen texture and of its view (D6: sRGB view, linear maths).
pub const OFFSCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

const BYTES_PER_PIXEL: u32 = 4;

/// Why reading the pixels back failed.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ReadbackError {
    #[error("mapping the readback buffer failed: {0}")]
    Map(String),
}

/// An RGBA8 sRGB texture that can be drawn into and read back.
pub struct OffscreenTarget {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    readback: wgpu::Buffer,
    size: PhysicalSize,
    padded_bytes_per_row: u32,
    /// Acquires still to refuse, set through [`SkipHandle`] (feature `test-util`).
    #[cfg(feature = "test-util")]
    skip: SkipHandle,
}

/// Makes the next acquires of an [`OffscreenTarget`] return `None`, as a surface does when
/// occluded or timed out. For testing the frame loop after the target has been handed over
/// (feature `test-util`, enabled only by dev-dependencies). Survives a resize.
#[cfg(feature = "test-util")]
#[derive(Clone, Debug, Default)]
pub struct SkipHandle(Arc<std::sync::atomic::AtomicU32>);

#[cfg(feature = "test-util")]
impl SkipHandle {
    /// The next `n` acquires are refused (replacing any count left).
    pub fn skip_frames(&self, n: u32) {
        self.0.store(n, std::sync::atomic::Ordering::Relaxed);
    }

    /// `true` if this acquire may proceed; consumes one skipped frame otherwise.
    fn take(&self) -> bool {
        self.0
            .try_update(
                std::sync::atomic::Ordering::Relaxed,
                std::sync::atomic::Ordering::Relaxed,
                |n| n.checked_sub(1),
            )
            .is_err()
    }
}

impl OffscreenTarget {
    /// Creates the target. A zero dimension is raised to 1 pixel.
    pub fn new(gpu: &Gpu, size: PhysicalSize) -> Self {
        let size = PhysicalSize::new(size.width.max(1), size.height.max(1));
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("mou.offscreen"),
            size: wgpu::Extent3d {
                width: size.width,
                height: size.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let padded_bytes_per_row =
            (size.width * BYTES_PER_PIXEL).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mou.offscreen.readback"),
            size: u64::from(padded_bytes_per_row) * u64::from(size.height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            texture,
            view,
            readback,
            size,
            padded_bytes_per_row,
            #[cfg(feature = "test-util")]
            skip: SkipHandle::default(),
        }
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        OFFSCREEN_FORMAT
    }

    pub fn size(&self) -> PhysicalSize {
        self.size
    }

    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    /// Recreates the texture if `size` differs from the current one.
    pub fn resize(&mut self, gpu: &Gpu, size: PhysicalSize) {
        if size != self.size {
            #[cfg(feature = "test-util")]
            let skip = self.skip.clone();
            *self = Self::new(gpu, size);
            #[cfg(feature = "test-util")]
            {
                self.skip = skip;
            }
        }
    }

    /// A handle that makes the next acquires of this target fail (feature `test-util`).
    #[cfg(feature = "test-util")]
    pub fn skip_handle(&self) -> SkipHandle {
        self.skip.clone()
    }

    /// `true` if this acquire may proceed: always, unless a test asked to skip frames.
    #[allow(clippy::unused_self)]
    pub(crate) fn take_skip(&self) -> bool {
        #[cfg(feature = "test-util")]
        {
            self.skip.take()
        }
        #[cfg(not(feature = "test-util"))]
        {
            true
        }
    }

    /// Records a copy of the texture into the readback buffer.
    /// Submit `encoder` before calling [`read_pixels`](Self::read_pixels).
    pub fn copy_to_readback(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.padded_bytes_per_row),
                    rows_per_image: Some(self.size.height),
                },
            },
            wgpu::Extent3d {
                width: self.size.width,
                height: self.size.height,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Reads back the pixels copied by the last submitted
    /// [`copy_to_readback`](Self::copy_to_readback): tightly packed rows, sRGB-encoded RGBA8.
    ///
    /// On native backends this blocks until the GPU is done; on WebGPU the browser
    /// resolves the map asynchronously. Allocates: not for the frame loop.
    ///
    /// # Errors
    ///
    /// [`ReadbackError::Map`] if the buffer cannot be mapped.
    pub async fn read_pixels(&self, gpu: &Gpu) -> Result<Vec<u8>, ReadbackError> {
        let slot = Arc::new(Mutex::new(MapSlot::default()));
        let callback_slot = Arc::clone(&slot);
        self.readback
            .map_async(wgpu::MapMode::Read, .., move |result| {
                let mut slot = callback_slot.lock().unwrap_or_else(PoisonError::into_inner);
                slot.result = Some(result.map_err(|e| e.to_string()));
                if let Some(waker) = slot.waker.take() {
                    waker.wake();
                }
            });
        // Native: drives the map callback. WebGPU: no effect, the browser calls it.
        if let Err(e) = gpu.device.poll(wgpu::PollType::wait_indefinitely()) {
            tracing::debug!("poll before readback: {e}");
        }
        MapFuture { slot }.await.map_err(ReadbackError::Map)?;

        let row_bytes = (self.size.width * BYTES_PER_PIXEL) as usize;
        let mut pixels = Vec::with_capacity(row_bytes * self.size.height as usize);
        {
            let mapped = self
                .readback
                .get_mapped_range(..)
                .map_err(|e| ReadbackError::Map(e.to_string()))?;
            for row in mapped.chunks_exact(self.padded_bytes_per_row as usize) {
                pixels.extend_from_slice(&row[..row_bytes]);
            }
        }
        self.readback.unmap();
        Ok(pixels)
    }
}

#[derive(Default)]
struct MapSlot {
    result: Option<Result<(), String>>,
    waker: Option<Waker>,
}

/// Resolves when the `map_async` callback has run.
struct MapFuture {
    slot: Arc<Mutex<MapSlot>>,
}

impl Future for MapFuture {
    type Output = Result<(), String>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(result) = slot.result.take() {
            return Poll::Ready(result);
        }
        slot.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}
