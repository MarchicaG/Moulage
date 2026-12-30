//! GPU pass timers built on timestamp queries (R3).
//!
//! Timestamps are written only at pass boundaries (`timestamp_writes`), the one form
//! WebGPU allows. Each slot of a ring of [`READBACK_RING`] slots owns a range of one
//! shared query set and a readback buffer, mapped asynchronously:
//! [`GpuTimers::latest`] lags the current frame by 2–4 drawn frames. Without `TIMESTAMP_QUERY`
//! the timers are inert and every method is a no-op.
//!
//! The queries of frame N are resolved in the encoder of the next drawn frame, not in
//! their own: on Metal (wgpu 30, Apple M6) a resolve recorded in the same command
//! buffer as the pass reads the end-of-pass sample before it lands, so `end` holds a
//! stale value (see `docs/DECISIONS.md`). One query set for the whole ring, not one per
//! slot: wgpu tracks every query set used by an encoder, and a second one costs extra
//! allocations per frame. Readings with a missing timestamp or with `end < begin` are
//! discarded and counted ([`GpuTimers::discarded`]); `latest` keeps the last valid frame.
//! `end == begin` is valid: browsers quantize timestamps, so a short pass can read 0 ms.
//!
//! Measuring costs a resolve, a copy and a `map_async` per drawn frame, so it can be paused
//! ([`GpuTimers::set_measuring`]) when nobody reads the timings. Paused, no pass is timed and
//! nothing is resolved or mapped; readings still in flight are dropped when they land.
//!
//! Frame protocol:
//! [`begin_frame`](GpuTimers::begin_frame) → passes ask for
//! [`render_pass`](GpuTimers::render_pass) / [`compute_pass`](GpuTimers::compute_pass) →
//! [`resolve`](GpuTimers::resolve) on the frame encoder → submit →
//! [`end_frame`](GpuTimers::end_frame).
//!
//! All buffers and vectors are created in [`GpuTimers::new`]; a steady-state frame
//! allocates nothing in this module (wgpu boxes the `map_async` callback internally).

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::gpu::Gpu;

/// Number of slots (query range + readback buffer) in the ring.
pub const READBACK_RING: usize = RING as usize;
const RING: u32 = 3;

/// Largest `max_passes` accepted: two queries per pass for each slot of the ring.
pub const MAX_TIMED_PASSES: u32 = wgpu::QUERY_SET_MAX_QUERIES / (2 * RING);

/// GPU time of one pass in a measured frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassTiming {
    pub label: &'static str,
    pub gpu_ms: f32,
}

/// Free for a new frame.
const FREE: u8 = 0;
/// Passes submitted; queries wait to be resolved by the next frame.
const RECORDED: u8 = 1;
/// Resolved and submitted; map requested.
const PENDING: u8 = 2;
/// Mapped, ready to read (set by the map callback).
const READY: u8 = 3;
/// Mapping failed (set by the map callback).
const FAILED: u8 = 4;

#[derive(Debug)]
struct Slot {
    /// First query of this slot's range in the shared query set.
    base: u32,
    buffer: wgpu::Buffer,
    /// One of the states above; `READY`/`FAILED` are written by the map callback.
    state: Arc<AtomicU8>,
    labels: Vec<&'static str>,
    serial: u64,
}

#[derive(Debug)]
struct Active {
    query_set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    slots: [Slot; READBACK_RING],
    max_passes: u32,
    /// Nanoseconds per timestamp tick.
    period_ns: f64,
    /// Slot measuring the current frame; `None` when every slot is busy.
    current: Option<usize>,
    /// Slot measured by the last submitted frame, waiting for its resolve.
    to_resolve: Option<usize>,
    /// Slot whose resolve was recorded in the current frame's encoder.
    resolving: Option<usize>,
    /// `resolve` was called for the current frame.
    resolved: bool,
    next_serial: u64,
    latest_serial: Option<u64>,
    discarded: u64,
    /// Frames are measured (see [`GpuTimers::set_measuring`]).
    measuring: bool,
    /// Readings of frames with a serial below this one were measured before the last pause:
    /// they are dropped unread.
    first_fresh_serial: u64,
}

/// Per-pass GPU timing.
#[derive(Debug, Default)]
pub struct GpuTimers {
    active: Option<Active>,
    latest: Vec<PassTiming>,
}

impl GpuTimers {
    /// Timers that measure nothing; usable on every device.
    pub fn inert() -> Self {
        Self::default()
    }

    /// Timers for up to `max_passes` passes per frame (clamped to [`MAX_TIMED_PASSES`]).
    ///
    /// Inert when the device lacks `TIMESTAMP_QUERY` or `max_passes` is 0.
    pub fn new(gpu: &Gpu, max_passes: u32) -> Self {
        let max_passes = max_passes.min(MAX_TIMED_PASSES);
        if !gpu.caps.timestamp_query || max_passes == 0 {
            return Self::inert();
        }
        let device = &gpu.device;
        let bytes = u64::from(max_passes * 2) * u64::from(wgpu::QUERY_SIZE);
        let resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mou.timers.resolve"),
            size: bytes,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let per_slot = max_passes * 2;
        let query_set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("mou.timers"),
            ty: wgpu::QueryType::Timestamp,
            count: per_slot * RING,
        });
        let mut base = 0;
        let slots = std::array::from_fn(|_| Slot {
            base: {
                let b = base;
                base += per_slot;
                b
            },
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("mou.timers.readback"),
                size: bytes,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            state: Arc::new(AtomicU8::new(FREE)),
            labels: Vec::with_capacity(max_passes as usize),
            serial: 0,
        });
        Self {
            active: Some(Active {
                query_set,
                resolve,
                slots,
                max_passes,
                period_ns: f64::from(gpu.queue.get_timestamp_period()),
                current: None,
                to_resolve: None,
                resolving: None,
                resolved: false,
                next_serial: 0,
                latest_serial: None,
                discarded: 0,
                measuring: true,
                first_fresh_serial: 0,
            }),
            latest: Vec::with_capacity(max_passes as usize),
        }
    }

    /// The device supports timestamps and these timers record them.
    pub fn is_enabled(&self) -> bool {
        self.active.is_some()
    }

    /// Turns measuring on (the default) or off; cheap when the state does not change.
    /// Call between frames, not between [`begin_frame`](Self::begin_frame) and
    /// [`end_frame`](Self::end_frame).
    ///
    /// Off: frames are not timed and no resolve, copy or `map_async` is recorded. The frame
    /// waiting for its resolve is dropped; readings already mapping are unmapped unread when
    /// they land. On again: [`latest`](Self::latest) is cleared and fills with frames measured
    /// from now on, never with a reading from before the pause.
    pub fn set_measuring(&mut self, on: bool) {
        let Some(active) = &mut self.active else {
            return;
        };
        if active.measuring == on {
            return;
        }
        active.measuring = on;
        if on {
            self.latest.clear();
            return;
        }
        active.first_fresh_serial = active.next_serial;
        // Queries written but never resolved: nothing is mapped, the slot is simply free.
        for j in [active.to_resolve.take(), active.resolving.take()]
            .into_iter()
            .flatten()
        {
            active.slots[j].state.store(FREE, Ordering::Release);
        }
        active.current = None;
        active.resolved = false;
    }

    /// Frames are being measured: timestamps are supported and measuring is on.
    pub fn is_measuring(&self) -> bool {
        self.active.as_ref().is_some_and(|a| a.measuring)
    }

    /// Collects finished readings and picks a free slot for this frame.
    /// When none is free the frame is not measured.
    pub fn begin_frame(&mut self) {
        let Some(active) = &mut self.active else {
            return;
        };
        active.collect(&mut self.latest);
        // `end_frame` was not called: the previous encoder was dropped unsubmitted,
        // so its resolve never ran and must be recorded again.
        if let Some(j) = active.resolving.take() {
            active.to_resolve = Some(j);
        }
        active.resolved = false;
        active.current = if active.measuring {
            active
                .slots
                .iter()
                .position(|s| s.state.load(Ordering::Acquire) == FREE)
        } else {
            None
        };
        if let Some(i) = active.current {
            active.slots[i].labels.clear();
        }
    }

    /// Timestamp writes for a render pass named `label`, or `None` if this frame is
    /// not measured or the pass budget is used up.
    pub fn render_pass(
        &mut self,
        label: &'static str,
    ) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let (query_set, begin) = self.active.as_mut()?.claim(label)?;
        Some(wgpu::RenderPassTimestampWrites {
            query_set,
            beginning_of_pass_write_index: Some(begin),
            end_of_pass_write_index: Some(begin + 1),
        })
    }

    /// Timestamp writes for a compute pass named `label`; see [`render_pass`](Self::render_pass).
    pub fn compute_pass(
        &mut self,
        label: &'static str,
    ) -> Option<wgpu::ComputePassTimestampWrites<'_>> {
        let (query_set, begin) = self.active.as_mut()?.claim(label)?;
        Some(wgpu::ComputePassTimestampWrites {
            query_set,
            beginning_of_pass_write_index: Some(begin),
            end_of_pass_write_index: Some(begin + 1),
        })
    }

    /// Closes the current frame to new passes and records the copy of the previous
    /// measured frame's timestamps into its readback buffer.
    /// Call once, after the last timed pass, on the encoder that is submitted.
    pub fn resolve(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let Some(active) = &mut self.active else {
            return;
        };
        if active.resolved {
            return;
        }
        active.resolved = true;
        let Some(j) = active.to_resolve.take() else {
            return;
        };
        let slot = &active.slots[j];
        // `to_resolve` only holds slots with 1..=max_passes passes.
        let queries = u32::try_from(slot.labels.len() * 2).unwrap_or(0);
        let bytes = u64::from(queries) * u64::from(wgpu::QUERY_SIZE);
        let range = slot.base..slot.base + queries;
        encoder.resolve_query_set(&active.query_set, range, &active.resolve, 0);
        encoder.copy_buffer_to_buffer(&active.resolve, 0, &slot.buffer, 0, bytes);
        active.resolving = Some(j);
    }

    /// Call after the submit that contains [`resolve`](Self::resolve): starts the
    /// asynchronous read of the slot resolved in this frame, hands this frame's
    /// queries to the next resolve, and polls the device without blocking.
    pub fn end_frame(&mut self, gpu: &Gpu) {
        let Some(active) = &mut self.active else {
            return;
        };
        if let Some(j) = active.resolving.take() {
            let slot = &mut active.slots[j];
            slot.state.store(PENDING, Ordering::Release);
            let state = Arc::clone(&slot.state);
            slot.buffer
                .map_async(wgpu::MapMode::Read, .., move |result| {
                    let next = if result.is_ok() { READY } else { FAILED };
                    state.store(next, Ordering::Release);
                });
        }
        if let (Some(i), true) = (active.current.take(), active.resolved) {
            let slot = &mut active.slots[i];
            if !slot.labels.is_empty() {
                slot.serial = active.next_serial;
                active.next_serial += 1;
                slot.state.store(RECORDED, Ordering::Release);
                active.to_resolve = Some(i);
            }
        }
        active.resolved = false;
        // Native: fires map callbacks that are already due. WebGPU: no effect.
        // Paused, only while a reading from before the pause is still mapping.
        let mapping = || {
            active
                .slots
                .iter()
                .any(|s| s.state.load(Ordering::Acquire) == PENDING)
        };
        if (active.measuring || mapping())
            && let Err(e) = gpu.device.poll(wgpu::PollType::Poll)
        {
            tracing::debug!("timer poll: {e}");
        }
    }

    /// Pass timings of the most recent measured frame read back with valid timestamps.
    /// Empty until the first valid reading arrives, and always empty when inert.
    pub fn latest(&self) -> &[PassTiming] {
        &self.latest
    }

    /// Serial of the frame [`latest`](Self::latest) was read from: it grows by one with every
    /// measured frame, so a new reading has a new serial. `None` until the first valid
    /// reading, and always when inert.
    pub fn latest_serial(&self) -> Option<u64> {
        self.active.as_ref().and_then(|a| a.latest_serial)
    }

    /// Frames read back and discarded because a timestamp was missing or did not
    /// increase. Always 0 when inert.
    pub fn discarded(&self) -> u64 {
        self.active.as_ref().map_or(0, |a| a.discarded)
    }
}

impl Active {
    /// Reserves two query indices for a pass of the current frame.
    fn claim(&mut self, label: &'static str) -> Option<(&wgpu::QuerySet, u32)> {
        let i = self.current?;
        if self.resolved {
            return None;
        }
        let slot = &mut self.slots[i];
        let index = u32::try_from(slot.labels.len()).ok()?;
        if index >= self.max_passes {
            return None;
        }
        slot.labels.push(label);
        Some((&self.query_set, slot.base + index * 2))
    }

    /// Reads every mapped slot; `latest` keeps the newest valid frame.
    fn collect(&mut self, latest: &mut Vec<PassTiming>) {
        for slot in &mut self.slots {
            match slot.state.load(Ordering::Acquire) {
                READY => {
                    let fresh = slot.serial >= self.first_fresh_serial;
                    let newer = self.latest_serial.is_none_or(|s| slot.serial > s);
                    if fresh && newer {
                        match read_slot(slot, self.period_ns, latest) {
                            Reading::Valid => self.latest_serial = Some(slot.serial),
                            Reading::Invalid => self.discarded += 1,
                            Reading::Unmapped => {}
                        }
                    }
                    slot.buffer.unmap();
                    slot.state.store(FREE, Ordering::Release);
                }
                FAILED => {
                    tracing::debug!("timer readback failed to map");
                    slot.state.store(FREE, Ordering::Release);
                }
                _ => {}
            }
        }
    }
}

enum Reading {
    Valid,
    Invalid,
    Unmapped,
}

/// Converts the timestamps of `slot` into `out`; `out` is untouched unless valid.
fn read_slot(slot: &Slot, period_ns: f64, out: &mut Vec<PassTiming>) -> Reading {
    let bytes = slot.labels.len() as u64 * 2 * u64::from(wgpu::QUERY_SIZE);
    let Ok(view) = slot.buffer.get_mapped_range(..bytes) else {
        return Reading::Unmapped;
    };
    if timings_from_ticks(&view, &slot.labels, period_ns, out) {
        Reading::Valid
    } else {
        Reading::Invalid
    }
}

/// Converts resolved timestamps (`begin, end` per pass, little-endian `u64` ticks)
/// into `out`, one entry per label.
///
/// Returns `false` and leaves `out` untouched if the data is short or any pass has a
/// zero timestamp or `end < begin`: such a reading comes from samples that were not
/// written in time. `end == begin` is kept as 0 ms: browsers quantize timestamps
/// (Chrome to 65.5 µs), so a short pass can begin and end on the same tick.
fn timings_from_ticks(
    raw: &[u8],
    labels: &[&'static str],
    period_ns: f64,
    out: &mut Vec<PassTiming>,
) -> bool {
    let pairs = raw.as_chunks::<16>().0;
    if pairs.len() < labels.len() {
        return false;
    }
    let ticks = |pair: &[u8; 16]| {
        let (begin, end) = pair.split_at(8);
        (
            u64::from_le_bytes(begin.try_into().unwrap_or_default()),
            u64::from_le_bytes(end.try_into().unwrap_or_default()),
        )
    };
    let valid = pairs[..labels.len()].iter().all(|pair| {
        let (begin, end) = ticks(pair);
        begin != 0 && end != 0 && end >= begin
    });
    if !valid {
        return false;
    }
    out.clear();
    for (&label, pair) in labels.iter().zip(pairs) {
        let (begin, end) = ticks(pair);
        // Tick deltas of one frame are far below 2^52: the f64 conversion is exact.
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
        let gpu_ms = ((end - begin) as f64 * period_ns / 1.0e6) as f32;
        out.push(PassTiming { label, gpu_ms });
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(ticks: &[u64]) -> Vec<u8> {
        ticks.iter().flat_map(|t| t.to_le_bytes()).collect()
    }

    const VALID: PassTiming = PassTiming {
        label: "old",
        gpu_ms: 1.5,
    };

    #[test]
    fn converts_tick_deltas_with_the_period() {
        let mut out = vec![VALID];
        let ok = timings_from_ticks(
            &raw(&[1_000, 3_000, 5_000, 5_500]),
            &["sim", "main"],
            2.0,
            &mut out,
        );
        assert!(ok);
        assert_eq!(
            out,
            [
                PassTiming {
                    label: "sim",
                    gpu_ms: 0.004
                },
                PassTiming {
                    label: "main",
                    gpu_ms: 0.001
                },
            ]
        );
    }

    #[test]
    fn invalid_readings_leave_the_last_valid_one() {
        let cases: [&[u64]; 5] = [
            &[0, 0],
            &[0, 500],
            &[500, 0],
            // Metal: the end sample of the previous frame.
            &[207_282_448_511_458, 207_282_448_202_375],
            // Short data.
            &[500],
        ];
        for ticks in cases {
            let mut out = vec![VALID];
            assert!(
                !timings_from_ticks(&raw(ticks), &["main"], 1.0, &mut out),
                "{ticks:?} accepted"
            );
            assert_eq!(out, [VALID], "{ticks:?} changed the last reading");
        }
    }

    #[test]
    fn equal_timestamps_are_a_zero_time_pass() {
        let mut out = vec![VALID];
        assert!(timings_from_ticks(
            &raw(&[500, 500]),
            &["main"],
            1.0,
            &mut out
        ));
        assert_eq!(
            out,
            [PassTiming {
                label: "main",
                gpu_ms: 0.0
            }]
        );
    }

    #[test]
    fn one_invalid_pass_discards_the_whole_frame() {
        let mut out = vec![VALID];
        let ok = timings_from_ticks(&raw(&[100, 200, 300, 0]), &["a", "b"], 1.0, &mut out);
        assert!(!ok);
        assert_eq!(out, [VALID]);
    }
}
