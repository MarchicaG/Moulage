//! What [`ClothState`](super::ClothState) keeps for the cloth taken with the mouse: the
//! pipelines and the bindings of [`grab`](crate::gpu::grab), the answer of a pick on its
//! way back, and what is held.
//!
//! The sixteen bytes of a pick come back as the reading of the rest does
//! ([`rest`](crate::gpu::rest)): copied in the frame, mapped after its submit, read some
//! frames later, never waited for. One pick at a time.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use glam::Vec3;

use crate::gpu::grab::{self, Grab, GrabBindings, GrabBlock, PICK_BYTES};
use crate::gpu::solver::Grabbing;
use crate::grab::{GRAB_MAX, GrabVertex, GrabWork, PickHit, follow, select};
use crate::pack::Garment;

const IDLE: u8 = 0;
const RECORDED: u8 = 1;
const MAPPING: u8 = 2;
const READY: u8 = 3;
const FAILED: u8 = 4;

/// Label of the pass of a pick, in the timings.
pub const PICK_LABEL: &str = "sim.pick";

/// How far from where it was taken the cloth is pulled, mm: past what a garment gives
/// anywhere, and short of what sends it round the body.
pub const LEASH_MM: f32 = 300.0;

/// `wanted`, or the point of the leash nearest to it; `anchor` if it is not finite.
fn leash(anchor: Vec3, wanted: Vec3) -> Vec3 {
    let gap = wanted - anchor;
    let length = gap.length();
    if !length.is_finite() {
        return anchor;
    }
    if length <= LEASH_MM {
        return wanted;
    }
    anchor + gap * (LEASH_MM / length)
}

/// The cloth held.
#[derive(Clone, Copy, Debug)]
struct Held {
    /// The point taken, where it was taken.
    anchor: Vec3,
    /// Where it must go now.
    target: Vec3,
    count: u32,
    /// No step has measured the offsets yet.
    seize: bool,
}

#[derive(Debug)]
pub(super) struct Hand {
    grab: Grab,
    bindings: Option<GrabBindings>,
    /// Which rows of the contact the bindings hold ([`Contact::rows`]); `None` for none.
    ///
    /// [`Contact::rows`]: crate::gpu::contact::Contact::rows
    rows: Option<u64>,
    readback: wgpu::Buffer,
    /// Where the answer is: [`IDLE`] … [`FAILED`]; the map callback writes it.
    state: Arc<AtomicU8>,
    tag: u64,
    /// The garment changed since the pick on its way: its triangle means nothing.
    stale: bool,
    held: Option<Held>,
    work: GrabWork,
    list: Vec<GrabVertex>,
}

impl Hand {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        Self {
            grab: Grab::new(device),
            bindings: None,
            rows: None,
            readback: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("mou.sim.pick.readback"),
                size: PICK_BYTES,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            state: Arc::new(AtomicU8::new(IDLE)),
            tag: 0,
            stale: false,
            held: None,
            work: GrabWork::default(),
            list: Vec::with_capacity(GRAB_MAX),
        }
    }

    /// Another garment is in the buffers, or the same one from its pose: what was held is
    /// let go and a pick on its way will say nothing.
    pub(super) fn let_go(&mut self) {
        self.held = None;
        self.stale = true;
    }

    /// No garment: nothing can be taken.
    pub(super) fn drop_garment(&mut self) {
        self.let_go();
        self.bindings = None;
    }

    /// Bound, and with the rows of the contact `rows` names (none for `None`).
    pub(super) fn bound_to(&self, rows: Option<u64>) -> bool {
        self.bindings.is_some() && self.rows == rows
    }

    /// Whether the hand reads the rows of the contact ([`GrabBindings::feels`]).
    pub(super) fn feels(&self) -> bool {
        self.bindings.as_ref().is_some_and(GrabBindings::feels)
    }

    /// On the buffers of a garment; `near` is the rows of its contact and the number that
    /// names them, by which the hand gives ([`felt`](crate::grab::felt)).
    pub(super) fn bind(
        &mut self,
        device: &wgpu::Device,
        [positions, disp, delta, indices]: [&wgpu::Buffer; 4],
        near: Option<(&wgpu::Buffer, u64)>,
        [vertices, triangles]: [u32; 2],
    ) {
        self.rows = near.map(|(_, made)| made);
        self.bindings = Some(self.grab.bind(
            device,
            positions,
            [disp, delta],
            indices,
            near.map(|(rows, _)| rows),
            vertices,
            triangles,
        ));
    }

    pub(super) fn ready(&self) -> bool {
        self.bindings.is_some() && self.state.load(Ordering::Acquire) == IDLE
    }

    pub(super) fn pending(&self) -> bool {
        self.state.load(Ordering::Acquire) == MAPPING
    }

    pub(super) fn encode_pick(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        tag: u64,
        [origin, direction]: [Vec3; 2],
        timestamp_writes: Option<wgpu::ComputePassTimestampWrites<'_>>,
    ) -> bool {
        let Some(bindings) = self.bindings.as_ref().filter(|_| self.ready()) else {
            return false;
        };
        grab::write_ray(queue, bindings, origin, direction);
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(PICK_LABEL),
                timestamp_writes,
            });
            self.grab.encode_pick(&mut pass, bindings);
        }
        encoder.copy_buffer_to_buffer(bindings.result(), 0, &self.readback, 0, PICK_BYTES);
        self.tag = tag;
        self.stale = false;
        self.state.store(RECORDED, Ordering::Release);
        true
    }

    pub(super) fn submitted(&self) {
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

    pub(super) fn take(&mut self) -> Option<(u64, Option<PickHit>)> {
        let hit = match self.state.load(Ordering::Acquire) {
            READY => {
                let hit = self
                    .readback
                    .get_mapped_range(..)
                    .ok()
                    .and_then(|view| grab::hit_of(&view));
                self.readback.unmap();
                hit
            }
            FAILED => None,
            _ => return None,
        };
        self.state.store(IDLE, Ordering::Release);
        Some((self.tag, hit.filter(|_| !self.stale)))
    }

    pub(super) fn hold(
        &mut self,
        queue: &wgpu::Queue,
        garment: &Garment,
        hit: &PickHit,
        point: Vec3,
    ) -> bool {
        self.held = None;
        let Some(bindings) = &self.bindings else {
            return false;
        };
        if hit.triangle as usize >= garment.indices.len() / 3 {
            return false;
        }
        select(garment, hit, &mut self.work, &mut self.list);
        let Ok(count) = u32::try_from(self.list.len()) else {
            return false;
        };
        if count == 0 {
            return false;
        }
        grab::write_list(queue, bindings, &self.list);
        grab::write_block(queue, bindings, &GrabBlock::new(point, point, count));
        self.held = Some(Held {
            anchor: point,
            target: point,
            count,
            seize: true,
        });
        true
    }

    pub(super) fn pull(&mut self, queue: &wgpu::Queue, wanted: Vec3, dt: f32) {
        let (Some(held), Some(bindings)) = (&mut self.held, &self.bindings) else {
            return;
        };
        if !wanted.is_finite() {
            return;
        }
        let target = follow(held.target, leash(held.anchor, wanted), dt);
        if target != held.target {
            held.target = target;
            let block = GrabBlock::new(held.anchor, target, held.count);
            grab::write_block(queue, bindings, &block);
        }
    }

    pub(super) fn release(&mut self) {
        self.held = None;
    }

    pub(super) fn holds(&self) -> bool {
        self.held.is_some()
    }

    /// What the step being recorded is given, once per step: the first after the cloth was
    /// taken measures the offsets.
    pub(super) fn grabbing(&mut self) -> Option<Grabbing<'_>> {
        let held = self.held.as_mut()?;
        let bindings = self.bindings.as_ref()?;
        Some(Grabbing {
            grab: &self.grab,
            bindings,
            seize: std::mem::take(&mut held.seize),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_leash_holds_the_target_near_the_point_taken() {
        let anchor = Vec3::new(10.0, 700.0, 120.0);
        let near = anchor + Vec3::new(0.0, 299.0, 0.0);
        assert_eq!(leash(anchor, near), near);
        let far = leash(anchor, anchor + Vec3::new(3000.0, 4000.0, 0.0));
        assert!((far - (anchor + Vec3::new(180.0, 240.0, 0.0))).length() < 1e-2);
        for lost in [Vec3::NAN, Vec3::INFINITY, Vec3::MAX] {
            assert_eq!(leash(anchor, lost), anchor);
        }
        // However it is followed, the target stays on the leash.
        let mut target = anchor;
        for i in 0..400_u16 {
            let turn = f32::from(i) * 0.05;
            let wanted = anchor + 2000.0 * Vec3::new(turn.cos(), turn.sin(), 0.0);
            target = follow(target, leash(anchor, wanted), 1.0 / 30.0);
            assert!(target.distance(anchor) <= LEASH_MM + 1e-2);
        }
    }
}
