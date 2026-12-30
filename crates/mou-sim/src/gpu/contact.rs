//! What the garment on the GPU owns for the contact of cloth on cloth (AC-T07): the ten
//! storage buffers and the two uniform blocks of [`touch`], their bind groups, and the age
//! of the lists. [`ClothState`](crate::gpu::state::ClothState) holds one and is the only
//! one to use it.
//!
//! The buffers live as those of the garment do: written at every new revision, made anew
//! only when they are outgrown, never in a frame. A garment the device holds but whose
//! contact it does not (the rows of the edges are the largest buffer of all) falls without
//! the contact: that is an error here and not one of the garment.

use crate::cpu::Fabric;
use crate::gpu::cells::PARAMS_BYTES;
use crate::gpu::solver::{self, SolverBuffers, TOUCH_AGE_NEW, Touching};
use crate::gpu::state::{LimitsError, MIN_BYTES, STORAGE_USAGES, StateError, TEST_READBACK};
use crate::gpu::touch::{
    self, BLOCK_BYTES, Touch, TouchBindings, TouchBlock, TouchBuffers, TouchCounts, TouchError,
};
use crate::pack::Garment;
use crate::touch::TOUCH_REFRESH_GPU;

/// The storage buffers, in the order of [`LABELS`]: the three of the packing first.
const BUFFERS: usize = 10;
/// Where the rows of the vertices are among them.
const NEAR: usize = 3;

const LABELS: [&str; BUFFERS] = [
    "mou.cloth.touch_skip_offsets",
    "mou.cloth.touch_skip_entries",
    "mou.cloth.edge_ends",
    "mou.cloth.near",
    "mou.cloth.edge_near",
    "mou.cloth.push",
    "mou.cloth.touch_items",
    "mou.cloth.touch_cells",
    "mou.cloth.touch_cell_items",
    "mou.cloth.touch_block_sums",
];

/// See the [module docs](self).
#[derive(Debug)]
pub(crate) struct Contact {
    touch: Touch,
    buffers: [Option<wgpu::Buffer>; BUFFERS],
    /// [`TouchBlock`]: the garment and its fabric.
    block: wgpu::Buffer,
    /// The parameters of the table.
    params: wgpu::Buffer,
    /// `None` before the first garment with lists, or when the last one could not go on.
    bindings: Option<TouchBindings>,
    /// The blocks were written for the garment in the buffers: the steps run the contact.
    on: bool,
    /// Substeps since the lists were made.
    age: u32,
    /// Steps of the garment still to run before the first with the contact.
    wait: u32,
    /// How many times a buffer was made: who binds one besides the contact ([`Contact::rows`])
    /// binds again when it changes.
    made: u64,
}

impl Contact {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let uniform = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: solver::UNIFORM_USAGES,
                mapped_at_creation: false,
            })
        };
        Self {
            touch: Touch::new(device),
            buffers: Default::default(),
            block: uniform("mou.cloth.touch", BLOCK_BYTES),
            params: uniform("mou.cloth.touch_cells", PARAMS_BYTES),
            bindings: None,
            on: false,
            age: TOUCH_AGE_NEW,
            wait: 0,
            made: 0,
        }
    }

    /// No contact until another garment goes on; the buffers stay for it.
    pub(crate) fn drop_garment(&mut self) {
        self.bindings = None;
        self.on = false;
    }

    /// The lists of `garment` in the buffers, empty rows, everything bound with the buffers
    /// `solver` of the same garment. Off until [`Contact::write`].
    pub(crate) fn sync(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        garment: &Garment,
        solver: &SolverBuffers<'_>,
    ) -> Result<(), StateError> {
        self.drop_garment();
        let counts = TouchCounts::of(garment).map_err(StateError::Touch)?;
        let limits = device.limits();
        let largest = limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size);
        let packed = garment.touch_bytes();
        let packed = [packed.skip_offsets, packed.skip_entries, packed.edge_ends];
        let sizes: [u64; BUFFERS] = [
            packed[0].len() as u64,
            packed[1].len() as u64,
            packed[2].len() as u64,
            counts.near_bytes(),
            counts.edge_near_bytes(),
            counts.push_bytes(),
            counts.items_bytes(),
            counts.cells_bytes(),
            counts.cell_items_bytes(),
            counts.block_sums_bytes(),
        ];
        // All of them before the first is made: a contact that does not fit makes nothing.
        if let Some(&needed) = sizes.iter().find(|size| **size > largest) {
            return Err(StateError::Limits(LimitsError {
                limit: "max_storage_buffer_binding_size",
                needed,
                device: largest,
            }));
        }
        for ((slot, size), label) in self.buffers.iter_mut().zip(sizes).zip(LABELS) {
            if slot.as_ref().is_none_or(|b| b.size() < size) {
                *slot = Some(device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size: size.next_power_of_two().max(MIN_BYTES).min(largest),
                    usage: STORAGE_USAGES | TEST_READBACK,
                    mapped_at_creation: false,
                }));
                self.made += 1;
            }
        }
        for (buffer, data) in self.buffers.iter().zip(packed) {
            if let Some(buffer) = buffer.as_ref().filter(|_| !data.is_empty()) {
                queue.write_buffer(buffer, 0, data);
            }
        }
        let buffers = self
            .bound_with(solver)
            .ok_or(StateError::Touch(TouchError::NoLists))?;
        let bindings = self
            .touch
            .bind(device, &buffers, &counts)
            .map_err(StateError::Touch)?;
        touch::clear(queue, &buffers, &counts);
        self.bindings = Some(bindings);
        self.age = TOUCH_AGE_NEW;
        self.wait = 0;
        Ok(())
    }

    /// Writes the blocks for `garment`, the one of the last [`Contact::sync`], in `fabric`:
    /// the contact is on from the next step. The lists stay as they are. Whether there is
    /// a contact to turn on.
    pub(crate) fn write(
        &mut self,
        queue: &wgpu::Queue,
        garment: &Garment,
        fabric: &Fabric,
        solver: &SolverBuffers<'_>,
    ) -> bool {
        let Some(counts) = self.bindings.as_ref().map(|b| *b.counts()) else {
            return false;
        };
        let Some(buffers) = self.bound_with(solver) else {
            return false;
        };
        let block = TouchBlock::of(fabric, garment, &counts);
        touch::write_block(queue, &buffers, &block, &counts);
        self.on = true;
        true
    }

    /// The steps leave the contact out, and the lists are forgotten.
    pub(crate) fn stop(&mut self, queue: &wgpu::Queue, solver: &SolverBuffers<'_>) {
        self.on = false;
        self.age = TOUCH_AGE_NEW;
        if let Some(counts) = self.bindings.as_ref().map(|b| *b.counts())
            && let Some(buffers) = self.bound_with(solver)
        {
            touch::clear(queue, &buffers, &counts);
        }
    }

    /// The next `steps` steps leave the contact out; the lists are made after them.
    pub(crate) fn delay(&mut self, steps: u32) {
        self.wait = steps;
    }

    pub(crate) fn on(&self) -> bool {
        self.on && self.bindings.is_some()
    }

    /// What the next step runs, called once for each; `None` while the contact is off and
    /// in the steps [`Contact::delay`] asked for.
    pub(crate) fn touching(&mut self) -> Option<Touching<'_>> {
        if self.wait > 0 {
            self.wait -= 1;
            return None;
        }
        let bindings = self.bindings.as_ref().filter(|_| self.on)?;
        Some(Touching {
            touch: &self.touch,
            bindings,
            refresh: TOUCH_REFRESH_GPU,
            age: &mut self.age,
        })
    }

    /// The rows of the vertices of the garment bound, for the hand
    /// ([`Grab::bind`](crate::gpu::grab::Grab::bind)), and a number that changes whenever
    /// that buffer may be another. `None` for a garment without the contact.
    pub(crate) fn rows(&self) -> Option<(&wgpu::Buffer, u64)> {
        self.bindings.as_ref()?;
        Some((self.buffers[NEAR].as_ref()?, self.made))
    }

    /// Bytes of the buffers made for the garment.
    pub(crate) fn capacity(&self) -> u64 {
        self.buffers.iter().flatten().map(wgpu::Buffer::size).sum()
    }

    fn bound_with<'a>(&'a self, solver: &SolverBuffers<'a>) -> Option<TouchBuffers<'a>> {
        let [
            skip_offsets,
            skip_entries,
            edge_ends,
            near,
            edge_near,
            push,
            items,
            cells,
            cell_items,
            block_sums,
        ] = &self.buffers;
        Some(TouchBuffers {
            positions: solver.positions,
            disp: solver.disp,
            delta: solver.delta,
            indices: solver.indices,
            skip_offsets: skip_offsets.as_ref()?,
            skip_entries: skip_entries.as_ref()?,
            edge_ends: edge_ends.as_ref()?,
            near: near.as_ref()?,
            edge_near: edge_near.as_ref()?,
            push: push.as_ref()?,
            items: items.as_ref()?,
            cells: cells.as_ref()?,
            cell_items: cell_items.as_ref()?,
            block_sums: block_sums.as_ref()?,
            block: &self.block,
            params: &self.params,
        })
    }
}
