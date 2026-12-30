//! Where the garment is, read back once (M8): what the frame loop judges a flounce by when the
//! garment comes to rest, before it says so.
//!
//! Never in a frame that only draws or steps: the cloth is drawn from the buffers of the GPU. One
//! copy after a fall that ended, mapped like a reading of the rest ([`rest`](super::rest)): natively
//! the device must be polled while it is [`Look::pending`], in the browser the map comes by itself.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

const IDLE: u8 = 0;
const RECORDED: u8 = 1;
const MAPPING: u8 = 2;
const READY: u8 = 3;
const FAILED: u8 = 4;

/// The positions of a garment on their way back. The buffer is made at the first look and kept.
#[derive(Debug, Default)]
pub struct Look {
    readback: Option<wgpu::Buffer>,
    bytes: u64,
    tag: u64,
    state: Arc<AtomicU8>,
}

impl Look {
    /// Whether a copy waits for its map: natively, the device must be polled.
    pub fn pending(&self) -> bool {
        self.state.load(Ordering::Acquire) == MAPPING
    }

    /// Records the copy of the first `vertices` of `pos` (`vec4<f32>` each), tagged `tag`; returns
    /// whether it did: not while another is on its way, nor of nothing, nor past the buffer. Call
    /// [`Look::submitted`] after the submit of `encoder`.
    pub fn encode(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pos: &wgpu::Buffer,
        vertices: u32,
        tag: u64,
    ) -> bool {
        let bytes = u64::from(vertices) * 16;
        if bytes == 0 || pos.size() < bytes || self.state.load(Ordering::Acquire) != IDLE {
            return false;
        }
        let made = self.readback.take().filter(|b| b.size() >= bytes);
        let readback = made.unwrap_or_else(|| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("mou.sim.look"),
                size: bytes,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        });
        encoder.copy_buffer_to_buffer(pos, 0, &readback, 0, bytes);
        self.readback = Some(readback);
        (self.bytes, self.tag) = (bytes, tag);
        self.state.store(RECORDED, Ordering::Release);
        true
    }

    /// The encoder of [`Look::encode`] was submitted: its map is asked for. Nothing otherwise.
    pub fn submitted(&mut self) {
        let Some(readback) = &self.readback else {
            return;
        };
        if self.state.load(Ordering::Acquire) != RECORDED {
            return;
        }
        self.state.store(MAPPING, Ordering::Release);
        let state = Arc::clone(&self.state);
        readback.map_async(wgpu::MapMode::Read, ..self.bytes, move |result| {
            let next = if result.is_ok() { READY } else { FAILED };
            state.store(next, Ordering::Release);
        });
    }

    /// The tag of the copy on its way, once it is back, and what `read` says of the positions;
    /// `None` in its place if the map failed (a device lost). `None` before.
    pub fn take<T>(&mut self, read: impl FnOnce(&[[f32; 4]]) -> T) -> Option<(u64, Option<T>)> {
        let ready = match self.state.load(Ordering::Acquire) {
            READY => true,
            FAILED => false,
            _ => return None,
        };
        let mut said = None;
        if let Some(readback) = self.readback.as_ref().filter(|_| ready) {
            if let Ok(view) = readback.get_mapped_range(..self.bytes) {
                said = bytemuck::try_cast_slice(&view).ok().map(read);
            }
            readback.unmap();
        }
        self.state.store(IDLE, Ordering::Release);
        Some((self.tag, said))
    }
}
