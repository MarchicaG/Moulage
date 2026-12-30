//! The waistbands of the garment as worn (M8-T17): a strip above the border each is sewn to and
//! its button, drawn by `band.wgsl` in the light and the stitches of `cloth.wgsl`.
//!
//! | Buffer | Stride | Content per element |
//! | --- | --- | --- |
//! | `columns` | 32 | [`BandColumn`]: a line across the band, on the border |
//! | `heads` | 32 | [`BandHead`], one per band: its columns, its height, its button |
//!
//! The strip is raised in the vertex shader: from the positions of the garment straight up, held
//! off the skin by its distance field ([`ClothSkin`]), both read where the solver has them. Nothing of where the
//! band is ever passes through the CPU, and another height is 32 bytes written.

use crate::cloth::ClothBuffers;
use crate::scene_targets::DEPTH_FORMAT;

/// A line across a band, 32 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct BandColumn {
    /// It stands between these two vertices of the garment, `share` of the way.
    pub at: [u32; 2],
    pub share: f32,
    /// How far along the band, mm.
    pub along: f32,
    /// How many layers of the band it lies on: from 0 to 1.
    pub lift: f32,
    /// 0, or an end of the strip, closed: -1 the left one, 1 the right one.
    pub cap: f32,
    /// [`CLOTH_TRIM_REACH_MM`](crate::CLOTH_TRIM_REACH_MM) less the distance from the nearest
    /// seam of the band, mm.
    pub joint: f32,
    /// Which column of the ring it is, from [`BandHead::first`] on; a fraction is between that
    /// one and the next.
    pub ring: f32,
}

/// A band, 32 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct BandHead {
    /// Its columns: the first, and how many.
    pub columns: [u32; 2],
    /// Those of them that go once round the ring: the first, and how many (above 0).
    pub first: u32,
    pub ring: u32,
    /// How high it is, folded.
    pub height_mm: f32,
    /// 1 if it rises from the border, -1 if it hangs from it; 0 for a cuff, which goes on along the
    /// axis of its ring, away from the garment.
    pub up: f32,
    /// The column of the ring before its button and how far to the next; below 0 for none.
    pub button: f32,
    /// 0 if it does not open; 1 if its left end is above the other, -1 if its right end is.
    pub open: f32,
}

const ELEMENT: u64 = 32;
const _: () = assert!(size_of::<BandColumn>() as u64 == ELEMENT);
const _: () = assert!(size_of::<BandHead>() as u64 == ELEMENT);

/// The distance field of the skin, as the solver has it: the block that places it (`Field` of
/// `collide.wgsl` in `mou-sim`, 32 bytes) and its 3D texture.
#[derive(Clone, Debug)]
pub struct ClothSkin {
    pub field: wgpu::Buffer,
    pub texture: wgpu::TextureView,
}

/// The bands of a garment, as the renderer is given them.
#[derive(Clone, Debug)]
pub struct ClothBands {
    pub columns: wgpu::Buffer,
    /// Per column, the band it is of: `Uint32` per instance.
    pub owners: wgpu::Buffer,
    pub column_count: u32,
    pub heads: wgpu::Buffer,
    pub head_count: u32,
    pub skin: ClothSkin,
}

/// How the waistband of a fabric looks, beside the stitches of its edges and the metal of its
/// zip ([`crate::ZipStyle`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandStyle {
    /// How thick it is, folded, mm.
    pub thick_mm: f32,
    /// How wide its button is, mm; 0 for a hook inside, which is not seen.
    pub button_mm: f32,
}

impl BandStyle {
    /// Calico: two layers and what stiffens them, a button of its colour.
    pub const TELA: Self = Self {
        thick_mm: 1.8,
        button_mm: 14.0,
    };
}

/// The buffers of the bands of a garment. Their capacity only grows.
#[derive(Debug, Default)]
pub struct ClothBandBuffer {
    columns: Option<wgpu::Buffer>,
    owners: Option<wgpu::Buffer>,
    heads: Option<wgpu::Buffer>,
    column_count: u32,
    head_count: u32,
    /// What is in `columns` and in `owners`: another height writes neither.
    laid: Vec<BandColumn>,
    next: Vec<BandColumn>,
    of: Vec<u32>,
}

impl ClothBandBuffer {
    /// Writes the bands (none: nothing is drawn), outside the frame. Whether the renderer must
    /// be given the garment again: not for another height of the same bands.
    ///
    /// # Panics
    ///
    /// If a count does not fit in `u32`.
    pub fn write(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        columns: impl ExactSizeIterator<Item = BandColumn>,
        heads: impl ExactSizeIterator<Item = BandHead>,
    ) -> bool {
        let count = |n: usize| u32::try_from(n).expect("a few hundred");
        let counts = [count(columns.len()), count(heads.len())];
        let mut changed = counts != [self.column_count, self.head_count];
        [self.column_count, self.head_count] = counts;
        if counts.contains(&0) {
            return changed;
        }
        let vertex = wgpu::BufferUsages::VERTEX;
        let storage = wgpu::BufferUsages::STORAGE;
        let [columns_size, heads_size] = counts.map(|n| u64::from(n) * ELEMENT);
        let fresh = grow(&mut self.columns, device, columns_size, storage)
            | grow(&mut self.owners, device, u64::from(counts[0]) * 4, vertex);
        changed |= fresh | grow(&mut self.heads, device, heads_size, storage);
        let (Some(to_columns), Some(to_owners), Some(to_heads)) =
            (&self.columns, &self.owners, &self.heads)
        else {
            return changed;
        };
        self.next.clear();
        self.next.extend(columns);
        let laid = !fresh && self.next == self.laid;
        std::mem::swap(&mut self.laid, &mut self.next);
        self.of.clear();
        for (band, head) in (0_u32..).zip(heads) {
            let at = u64::from(band) * ELEMENT;
            queue.write_buffer(to_heads, at, bytemuck::bytes_of(&head));
            self.of
                .extend(std::iter::repeat_n(band, head.columns[1] as usize));
        }
        if !laid {
            queue.write_buffer(to_columns, 0, bytemuck::cast_slice(&self.laid));
            queue.write_buffer(to_owners, 0, bytemuck::cast_slice(&self.of));
        }
        changed
    }

    /// `None` if the garment has no band.
    pub fn bands(&self, skin: ClothSkin) -> Option<ClothBands> {
        if self.column_count == 0 || self.head_count == 0 {
            return None;
        }
        Some(ClothBands {
            columns: self.columns.clone()?,
            owners: self.owners.clone()?,
            column_count: self.column_count,
            heads: self.heads.clone()?,
            head_count: self.head_count,
            skin,
        })
    }
}

/// Makes the buffer of `slot` anew if it has less than `size` bytes; whether it did.
fn grow(
    slot: &mut Option<wgpu::Buffer>,
    device: &wgpu::Device,
    size: u64,
    usage: wgpu::BufferUsages,
) -> bool {
    if slot.as_ref().is_some_and(|b| b.size() >= size) {
        return false;
    }
    *slot = Some(device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("mou.cloth.band"),
        size: size.next_power_of_two(),
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    }));
    true
}

/// A vertex of the strip: its place on the profile (`vs_band`) and whether it is on the next
/// column.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct StripVertex {
    profile: [f32; 4],
    next: u32,
}

/// The attributes of [`StripVertex`] and of an owner.
const STRIP: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x4, 1 => Uint32];
const OWNER: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![2 => Uint32];
/// Those of [`DiscVertex`].
pub(crate) const DISC: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];

/// Rows up the outer side of the band.
const ROWS: u8 = 8;
/// Facets of the round top.
const ROUND: u8 = 6;

/// The strip between two columns, a triangle strip: under the seam, up the outer side, over the
/// top, down the inner side.
fn strip() -> Vec<StripVertex> {
    // Below the border, so that no light passes between the two.
    const TUCK: f32 = -0.35;
    let mut rows = vec![[0.0, TUCK, 0.0, -1.0], [0.0, TUCK, 1.0, -1.0]];
    rows.push([0.0, TUCK, 1.0, 0.0]);
    // The top is half a turn of half a thickness, its highest point at the height.
    let share = |k: u8| f32::from(k) / f32::from(ROWS);
    rows.extend((1..ROWS).map(|k| [share(k), 0.0, 1.0, 0.0]));
    rows.extend((0..=ROUND).map(|k| {
        let quarters = 2.0 * f32::from(k) / f32::from(ROUND);
        let (sin, cos) = (quarters * std::f32::consts::FRAC_PI_2).sin_cos();
        [1.0, 0.5 * sin - 0.5, 0.5 + 0.5 * cos, quarters]
    }));
    // As many rows as outside: a chord over a hollow waist would come out through that side.
    rows.extend((0..ROWS).rev().map(|k| [share(k), 0.0, 0.0, 2.0]));
    rows.into_iter()
        .flat_map(|profile| [1, 0].map(|next| StripVertex { profile, next }))
        .collect()
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct DiscVertex {
    at: [f32; 3],
    normal: [f32; 3],
}

/// A disc of radius 1 and height 1 with a round rim and a middle a little lower, three vertices
/// per triangle.
pub(crate) fn disc() -> Vec<DiscVertex> {
    const SIDES: u8 = 32;
    // Radius, height, and the direction of the surface: outwards, up.
    let rows: [[f32; 4]; 7] = [
        [0.94, 0.0, 1.0, 0.0],
        [1.0, 0.35, 1.0, 0.0],
        [0.97, 0.75, 0.75, 0.66],
        [0.86, 1.0, 0.0, 1.0],
        [0.72, 0.92, -0.45, 0.9],
        [0.60, 0.80, 0.0, 1.0],
        [0.0, 0.86, 0.0, 1.0],
    ];
    let vertex = |k: u8, [r, h, side, up]: [f32; 4]| {
        let angle = std::f32::consts::TAU * f32::from(k % SIDES) / f32::from(SIDES);
        let (sin, cos) = angle.sin_cos();
        DiscVertex {
            at: [r * cos, r * sin, h],
            normal: [side * cos, side * sin, up],
        }
    };
    let mut out = Vec::new();
    for pair in rows.windows(2) {
        for k in 0..SIDES {
            let [a, b] = [k, k + 1].map(|k| vertex(k, pair[0]));
            let [c, d] = [k, k + 1].map(|k| vertex(k, pair[1]));
            out.extend([a, b, d, a, d, c]);
        }
    }
    out
}

/// The pipelines of the bands.
pub(crate) struct BandPass {
    band: wgpu::RenderPipeline,
    button: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    strip: wgpu::Buffer,
    strip_count: u32,
    disc: wgpu::Buffer,
    disc_count: u32,
    /// What the shader reads of the garment given last, if it has a band.
    garment: Option<wgpu::BindGroup>,
}

/// The module of the pass: the cloth's and what the band adds.
const SOURCE: &str = concat!(
    include_str!("shaders/cloth.wgsl"),
    "\n",
    include_str!("shaders/skin.wgsl"),
    "\n",
    include_str!("shaders/band.wgsl")
);

fn vertex_entry(binding: u32, ty: wgpu::BindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX,
        ty,
        count: None,
    }
}

fn buffer_type(ty: wgpu::BufferBindingType, size: u64) -> wgpu::BindingType {
    wgpu::BindingType::Buffer {
        ty,
        has_dynamic_offset: false,
        min_binding_size: wgpu::BufferSize::new(size),
    }
}

/// What `skin.wgsl` binds in group 2 of whoever reads the field: the block, the texture.
const SKIN_BINDINGS: [u32; 2] = [7, 8];

/// The layout of the two of [`ClothSkin`] in group 2.
pub(crate) fn skin_layout() -> [wgpu::BindGroupLayoutEntry; 2] {
    let [field, texture] = SKIN_BINDINGS;
    [
        vertex_entry(field, buffer_type(wgpu::BufferBindingType::Uniform, 32)),
        vertex_entry(
            texture,
            wgpu::BindingType::Texture {
                // Read with `textureLoad` alone, as the solver does.
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D3,
                multisampled: false,
            },
        ),
    ]
}

impl ClothSkin {
    /// The entries of a group laid out as [`skin_layout`].
    pub(crate) fn entries(&self) -> [wgpu::BindGroupEntry<'_>; 2] {
        let [field, texture] = SKIN_BINDINGS;
        [
            wgpu::BindGroupEntry {
                binding: field,
                resource: self.field.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: texture,
                resource: wgpu::BindingResource::TextureView(&self.texture),
            },
        ]
    }

    /// The field of no skin, for a garment given without one: a node, far from any.
    pub(crate) fn none(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        // 100 mm as a half float.
        const FAR: u16 = 0x5640;
        let field = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mou.cloth.no_skin"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // The origin, one over the step; the nodes a side.
        let place = [[0, 0, 0, 1.0_f32.to_bits()], [1, 1, 1, 0]];
        queue.write_buffer(&field, 0, bytemuck::cast_slice(&place));
        let node = wgpu::Extent3d::default();
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("mou.cloth.no_skin"),
            size: node,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::R16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let layout = wgpu::TexelCopyBufferLayout::default();
        queue.write_texture(texture.as_image_copy(), &FAR.to_le_bytes(), layout, node);
        Self {
            field,
            texture: texture.create_view(&wgpu::TextureViewDescriptor::default()),
        }
    }
}

fn layout_entries() -> [wgpu::BindGroupLayoutEntry; 5] {
    let storage = |binding, size| {
        let ty = wgpu::BufferBindingType::Storage { read_only: true };
        vertex_entry(binding, buffer_type(ty, size))
    };
    let [field, texture] = skin_layout();
    [
        storage(0, 16),
        storage(1, ELEMENT),
        storage(2, ELEMENT),
        field,
        texture,
    ]
}

impl BandPass {
    /// `globals` is group 0, `cloth` the uniform of the cloth pass, group 1.
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        globals: &wgpu::BindGroupLayout,
        cloth: &wgpu::BindGroupLayout,
        color_format: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mou.band"),
            entries: &layout_entries(),
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mou.band"),
            source: wgpu::ShaderSource::Wgsl(SOURCE.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mou.band"),
            bind_group_layouts: &[Some(globals), Some(cloth), Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |[vertex, fragment]: [&str; 2], topology, buffers: &[_]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("mou.band"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(true),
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
                    entry_point: Some(fragment),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: color_format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let band = pipeline(
            ["vs_band", "fs_band"],
            wgpu::PrimitiveTopology::TriangleStrip,
            &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<StripVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &STRIP,
                }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: 4,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &OWNER,
                }),
            ],
        );
        let button_pipeline = pipeline(
            ["vs_button", "fs_button"],
            wgpu::PrimitiveTopology::TriangleList,
            &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<DiscVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &DISC,
            })],
        );
        let (strip, disc) = (strip(), disc());
        let buffer = |bytes: &[u8]| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("mou.band.shape"),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let count = |n: usize| u32::try_from(n).expect("a few hundred vertices");
        Self {
            band,
            button: button_pipeline,
            layout,
            strip: buffer(bytemuck::cast_slice(&strip)),
            strip_count: count(strip.len()),
            disc: buffer(bytemuck::cast_slice(&disc)),
            disc_count: count(disc.len()),
            garment: None,
        }
    }

    /// The garment changed: outside the frame.
    pub(crate) fn set(&mut self, device: &wgpu::Device, cloth: Option<&ClothBuffers>) {
        let garment = cloth.and_then(|c| Some((c, c.bands.as_ref()?)));
        self.garment = garment.map(|(c, bands)| {
            let buffers = [&c.positions, &bands.columns, &bands.heads];
            let [positions, columns, heads] = buffers.map(wgpu::Buffer::as_entire_binding);
            let [field, texture] = bands.skin.entries();
            let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("mou.band"),
                layout: &self.layout,
                entries: &[
                    entry(0, positions),
                    entry(1, columns),
                    entry(2, heads),
                    field,
                    texture,
                ],
            })
        });
    }

    /// Draws the bands; expects groups 0 and 1 of the cloth pass bound.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, bands: &ClothBands) {
        let Some(garment) = &self.garment else {
            return;
        };
        pass.set_pipeline(&self.band);
        pass.set_bind_group(2, garment, &[]);
        pass.set_vertex_buffer(0, self.strip.slice(..));
        pass.set_vertex_buffer(1, bands.owners.slice(..));
        pass.draw(0..self.strip_count, 0..bands.column_count);
        pass.set_pipeline(&self.button);
        pass.set_vertex_buffer(0, self.disc.slice(..));
        pass.draw(0..self.disc_count, 0..bands.head_count);
    }
}
