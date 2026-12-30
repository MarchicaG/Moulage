//! Whether the garment is at rest (M4-T17; D70, D81): a compute pass that reduces the
//! velocities of the garment to its fastest vertex in 16 bytes, read back without waiting,
//! and the rule that turns the readings into "at rest".
//!
//! **The pass** (`shaders/rest.wgsl`, [`LABEL`]): one workgroup of [`WORKGROUP_SIZE`] walks
//! the velocities and the positions and writes a [`Reading`]: the fastest vertex, mm/s, how
//! many vertices hold no finite number, and the highest vertex, mm (M4-b M3: a garment all
//! below the body slid off it). Three storage buffers: the velocities and the positions,
//! bound for exactly the vertices of the garment, and the reading.
//!
//! **The read back**, through a buffer of 16 bytes that only the queue writes and the CPU
//! maps: [`Rest::encode`] records the pass and the copy when no reading is on its way;
//! after the submit [`Rest::submitted`] asks for the map; [`Rest::take`] gives the reading
//! once the map is done, in a later frame. Nothing waits: natively the map is done by a
//! poll of the device (the frame loop polls while [`Rest::pending`]), on the web by the
//! browser. One reading at a time, tagged by whoever asked for it (the frame of the
//! simulation it reads), so a reading of an earlier garment can be told and dropped.
//!
//! **The rule** ([`Watch`], D81 as the GPU reads it): a reading every [`EVERY_FRAMES`]
//! frames of the simulation; one is quiet when the growth is over and no vertex is faster
//! than [`REST_SPEED_MM_S`]; [`QUIET_READINGS`] quiet ones in a row are rest.
//!
//! [`Rest::new`] makes the pipeline and the two small buffers, once per device;
//! [`Rest::bind`] the bind group, whenever the velocities are made anew or the vertex count
//! changes, never in a frame; the rest creates nothing.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::gpu::normals::{MAX_VERTICES, VEC4_BYTES, sized, storage, whole};

/// Label of the pass and of its timestamp query.
pub const LABEL: &str = "sim.rest";

/// Invocations of the one workgroup: the `@workgroup_size` of `shaders/rest.wgsl`.
pub const WORKGROUP_SIZE: u32 = 64;

/// Bytes of a [`Reading`] on the GPU.
pub const READING_BYTES: u64 = 16;

/// [`Reading::top_y`] when no position of the garment is finite: below anything.
pub const LOWEST: f32 = -3.0e38;

/// Frames of the simulation between two readings (D70).
pub const EVERY_FRAMES: u32 = 8;

/// Quiet readings in a row that are rest: 32 frames (D81 on the GPU).
pub const QUIET_READINGS: u32 = 4;

/// The fastest a vertex of a garment at rest may be, mm/s (D81).
pub const REST_SPEED_MM_S: f32 = 10.0;

/// Usages of the buffer the pass writes: written in compute, copied out.
const OUT_USAGES: wgpu::BufferUsages =
    wgpu::BufferUsages::STORAGE.union(wgpu::BufferUsages::COPY_SRC);
/// Usages of the buffer the CPU reads.
const READBACK_USAGES: wgpu::BufferUsages =
    wgpu::BufferUsages::MAP_READ.union(wgpu::BufferUsages::COPY_DST);

/// What the pass found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    /// The fastest vertex, mm/s; 0 without vertices.
    pub top_mm_s: f32,
    /// Vertices whose velocity is not a finite number: the garment blew up.
    pub not_finite: u32,
    /// Vertices read.
    pub vertices: u32,
    /// The highest finite position of the garment, mm (y up); [`LOWEST`] if none is.
    pub top_y: f32,
}

impl Reading {
    /// The 16 bytes of the pass, little-endian as WebGPU stores them.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let word = |k: usize| {
            let four: [u8; 4] = bytes.get(4 * k..4 * k + 4)?.try_into().ok()?;
            Some(u32::from_le_bytes(four))
        };
        Some(Self {
            top_mm_s: f32::from_bits(word(0)?),
            not_finite: word(1)?,
            vertices: word(2)?,
            top_y: f32::from_bits(word(3)?),
        })
    }
}

/// Why the velocities cannot be bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestError {
    /// No vertex.
    Empty,
    /// More than one dispatch of the other passes covers.
    TooManyVertices,
    /// The buffer of the velocities is shorter than the vertices asked for.
    BufferTooSmall,
}

impl std::fmt::Display for RestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Empty => "a garment with no vertex has no speed",
            Self::TooManyVertices => "more vertices than the simulation covers",
            Self::BufferTooSmall => "the velocities are shorter than the vertices of the garment",
        })
    }
}

impl std::error::Error for RestError {}

/// The velocities of one garment bound for the pass; made by [`Rest::bind`].
#[derive(Debug)]
pub struct RestBindings {
    bind_group: wgpu::BindGroup,
}

const IDLE: u8 = 0;
const RECORDED: u8 = 1;
const MAPPING: u8 = 2;
const READY: u8 = 3;
const FAILED: u8 = 4;

/// The pipeline of the pass, its two small buffers and the reading on its way.
#[derive(Debug)]
pub struct Rest {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
    out: wgpu::Buffer,
    readback: wgpu::Buffer,
    /// Where the reading is: [`IDLE`] … [`FAILED`]; the map callback writes it.
    state: Arc<AtomicU8>,
    /// The tag of the reading on its way.
    tag: u64,
}

impl Rest {
    /// Compiles the shader, makes the pipeline and the buffers of 16 bytes.
    pub fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mou.sim.rest"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/rest.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mou.sim.rest"),
            entries: &[
                storage(0, true, VEC4_BYTES),
                storage(1, false, READING_BYTES),
                storage(2, true, VEC4_BYTES),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mou.sim.rest"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("mou.sim.rest"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("rest_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let buffer = |label, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: READING_BYTES,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            layout,
            pipeline,
            out: buffer("mou.sim.rest", OUT_USAGES),
            readback: buffer("mou.sim.rest.readback", READBACK_USAGES),
            state: Arc::new(AtomicU8::new(IDLE)),
            tag: 0,
        }
    }

    /// Binds the velocities `vel` and the positions `pos` of a garment of `vertex_count`
    /// vertices, exactly those. Call when a buffer is made or replaced, not in the frame.
    ///
    /// # Errors
    /// [`RestError`] when there is no vertex, too many, or a buffer is short.
    pub fn bind(
        &self,
        device: &wgpu::Device,
        vel: &wgpu::Buffer,
        pos: &wgpu::Buffer,
        vertex_count: u32,
    ) -> Result<RestBindings, RestError> {
        if vertex_count == 0 {
            return Err(RestError::Empty);
        }
        if vertex_count > MAX_VERTICES {
            return Err(RestError::TooManyVertices);
        }
        let bytes = u64::from(vertex_count) * VEC4_BYTES;
        if vel.size() < bytes || pos.size() < bytes {
            return Err(RestError::BufferTooSmall);
        }
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mou.sim.rest"),
            layout: &self.layout,
            entries: &[
                sized(0, vel, bytes),
                whole(1, &self.out),
                sized(2, pos, bytes),
            ],
        });
        Ok(RestBindings { bind_group })
    }

    /// Whether a reading can be recorded: none is on its way.
    pub fn ready(&self) -> bool {
        self.state.load(Ordering::Acquire) == IDLE
    }

    /// Whether a reading waits for its map: natively, the device must be polled.
    pub fn pending(&self) -> bool {
        self.state.load(Ordering::Acquire) == MAPPING
    }

    /// Records the pass and the copy of its 16 bytes, tagged `tag`, if no reading is on its
    /// way; returns whether it did. Creates nothing. Call [`Rest::submitted`] after the
    /// submit of `encoder`.
    pub fn encode(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        bindings: &RestBindings,
        tag: u64,
        timestamp_writes: Option<wgpu::ComputePassTimestampWrites<'_>>,
    ) -> bool {
        if !self.ready() {
            return false;
        }
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(LABEL),
                timestamp_writes,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bindings.bind_group, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        encoder.copy_buffer_to_buffer(&self.out, 0, &self.readback, 0, READING_BYTES);
        self.tag = tag;
        self.state.store(RECORDED, Ordering::Release);
        true
    }

    /// The encoder of [`Rest::encode`] was submitted: the map of the reading is asked for.
    /// Nothing without a recorded reading.
    pub fn submitted(&mut self) {
        if self.state.load(Ordering::Acquire) != RECORDED {
            return;
        }
        self.state.store(MAPPING, Ordering::Release);
        let state = Arc::clone(&self.state);
        self.readback
            .map_async(wgpu::MapMode::Read, .., move |result| {
                let next = if result.is_ok() { READY } else { FAILED };
                state.store(next, Ordering::Release);
            });
    }

    /// The reading on its way, with its tag, once its map is done; `None` before. A map
    /// that failed (a device lost) gives `Err`. Either way the next reading may be
    /// recorded.
    pub fn take(&mut self) -> Option<(u64, Result<Reading, RestError>)> {
        match self.state.load(Ordering::Acquire) {
            READY => {
                let reading = self
                    .readback
                    .get_mapped_range(..)
                    .ok()
                    .and_then(|view| Reading::from_bytes(&view));
                self.readback.unmap();
                self.state.store(IDLE, Ordering::Release);
                Some((self.tag, reading.ok_or(RestError::BufferTooSmall)))
            }
            FAILED => {
                self.state.store(IDLE, Ordering::Release);
                Some((self.tag, Err(RestError::Empty)))
            }
            _ => None,
        }
    }
}

/// D81 as the GPU reads it: [`QUIET_READINGS`] quiet readings in a row, after the growth.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Watch {
    quiet: u32,
}

impl Watch {
    /// The rule starts again: a new garment, a new pose.
    pub fn reset(&mut self) {
        self.quiet = 0;
    }

    /// Takes a reading of the garment `seconds` into its fall, the growth lasting
    /// `growth_s`; returns whether the garment is at rest. A reading with a vertex that
    /// holds no number is never quiet.
    pub fn read(&mut self, seconds: f32, growth_s: f32, reading: &Reading) -> bool {
        let quiet =
            seconds >= growth_s && reading.not_finite == 0 && reading.top_mm_s < REST_SPEED_MM_S;
        self.quiet = if quiet { self.quiet + 1 } else { 0 };
        self.quiet >= QUIET_READINGS
    }

    /// Quiet readings in a row so far.
    pub fn quiet(&self) -> u32 {
        self.quiet
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(top_mm_s: f32) -> Reading {
        Reading {
            top_mm_s,
            not_finite: 0,
            vertices: 3,
            top_y: 0.0,
        }
    }

    #[test]
    fn four_quiet_readings_after_the_growth_are_rest() {
        let mut watch = Watch::default();
        // Quiet but growing: not counted.
        for t in [0.1, 0.5, 1.0, 1.4, 1.49] {
            assert!(!watch.read(t, 1.5, &reading(1.0)));
        }
        assert_eq!(watch.quiet(), 0);
        assert!(!watch.read(1.6, 1.5, &reading(9.9)));
        assert!(!watch.read(1.7, 1.5, &reading(9.9)));
        assert!(!watch.read(1.8, 1.5, &reading(9.9)));
        // A fast one starts again.
        assert!(!watch.read(1.9, 1.5, &reading(10.0)));
        assert_eq!(watch.quiet(), 0);
        for _ in 0..3 {
            assert!(!watch.read(2.0, 1.5, &reading(0.0)));
        }
        assert!(watch.read(2.0, 1.5, &reading(0.0)));
        watch.reset();
        assert_eq!(watch.quiet(), 0);
    }

    #[test]
    fn a_garment_that_blew_up_is_never_at_rest() {
        let mut watch = Watch::default();
        let broken = Reading {
            not_finite: 1,
            ..reading(0.0)
        };
        for _ in 0..10 {
            assert!(!watch.read(5.0, 1.5, &broken));
        }
    }

    #[test]
    fn the_bytes_of_a_reading() {
        let mut bytes = [0_u8; 16];
        bytes[..4].copy_from_slice(&12.5_f32.to_le_bytes());
        bytes[4..8].copy_from_slice(&2_u32.to_le_bytes());
        bytes[8..12].copy_from_slice(&5401_u32.to_le_bytes());
        bytes[12..].copy_from_slice(&(-812.25_f32).to_le_bytes());
        assert_eq!(
            Reading::from_bytes(&bytes),
            Some(Reading {
                top_mm_s: 12.5,
                not_finite: 2,
                vertices: 5401,
                top_y: -812.25,
            })
        );
        assert_eq!(Reading::from_bytes(&bytes[..12]), None);
    }
}
