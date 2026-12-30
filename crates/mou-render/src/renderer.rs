//! The `Renderer` trait and the per-frame data it receives (D5, D25).

use glam::{Mat4, Vec3};

use crate::body::{BodyBuffers, BodyPass};
use crate::cloth::{ClothBuffers, ClothMarks, ClothPass, ClothStyle};
use crate::gpu::Gpu;
use crate::lines::{LineBuffers, LinePass};
use crate::pieces::{PieceBuffers, PiecePass};
use crate::scene_targets::{SceneTargets, sample_count};
use crate::timers::GpuTimers;

/// Size of a render target in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PhysicalSize {
    pub width: u32,
    pub height: u32,
}

impl PhysicalSize {
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    /// A zero-area target: nothing can be drawn on it.
    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }
}

/// Background colour of [`FrameInput::default`], linear RGBA: near black.
pub const BACKGROUND_COLOR_LINEAR: [f32; 4] = [0.76, 0.79, 0.805, 1.0];

/// Body colour of [`FrameInput::default`], linear RGBA: a light neutral grey.
pub const DEFAULT_BODY_COLOR_LINEAR: [f32; 4] = [0.62, 0.60, 0.57, 1.0];

/// Direction towards the light of [`FrameInput::default`] (not normalised): above, in front,
/// slightly to the body's left (D15 axes).
pub const DEFAULT_LIGHT_DIR: Vec3 = Vec3::new(0.35, 0.8, 0.5);

/// Line bias of [`FrameInput::default`], mm towards the eye (D25).
pub const DEFAULT_LINE_BIAS_MM: f32 = 1.0;

/// Scene-level inputs for one frame.
///
/// [`Default`] has identity view and projection: callers set the camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameInput {
    /// World (mm) to view space, right-handed (D15).
    pub view: Mat4,
    /// View to clip space: reversed depth with an infinite far plane (D15). The near plane
    /// must be above 1 mm (`lines.wgsl` clips segments at `w = 1`).
    pub proj: Mat4,
    /// Camera position in world space (mm).
    pub eye: Vec3,
    /// Size of the drawn viewport in physical pixels.
    pub viewport_px: [f32; 2],
    /// Physical pixels per CSS pixel: line widths are in CSS pixels.
    pub px_scale: f32,
    /// Background colour, linear RGBA (D6).
    pub clear_color: [f32; 4],
    /// Direction towards the light, world space; normalised by the renderer.
    pub light_dir: Vec3,
    /// Body colour, linear RGBA; opaque in practice.
    pub body_color: [f32; 4],
    /// Lines are drawn this many mm nearer to the eye than their points (D25).
    pub line_bias_mm: f32,
}

impl Default for FrameInput {
    fn default() -> Self {
        Self {
            view: Mat4::IDENTITY,
            proj: Mat4::IDENTITY,
            eye: Vec3::ZERO,
            viewport_px: [1.0, 1.0],
            px_scale: 1.0,
            clear_color: BACKGROUND_COLOR_LINEAR,
            light_dir: DEFAULT_LIGHT_DIR,
            body_color: DEFAULT_BODY_COLOR_LINEAR,
            line_bias_mm: DEFAULT_LINE_BIAS_MM,
        }
    }
}

impl FrameInput {
    /// World (mm) to clip space: `proj * view`.
    pub fn view_proj(&self) -> Mat4 {
        self.proj * self.view
    }
}

/// GPU resources borrowed by a renderer for one frame.
///
/// The encoder is owned by the caller so that simulation and rendering end up
/// in the same submit (D4).
pub struct FrameCx<'a> {
    pub encoder: &'a mut wgpu::CommandEncoder,
    /// sRGB view to draw into: a surface texture or an offscreen texture.
    pub target: &'a wgpu::TextureView,
    pub timers: &'a mut GpuTimers,
}

/// Draws a frame into the view it receives. Not `Send`: wgpu types are not `Send` on wasm.
pub trait Renderer {
    /// The size of the views passed to [`render`](Self::render) from now on. The renderer's
    /// own textures are recreated here, never during a frame.
    fn resize(&mut self, size: PhysicalSize);
    fn render(&mut self, cx: &mut FrameCx<'_>, input: &FrameInput);

    /// The garment to draw, or `None` for none (M4-T08, D66). The buffers are owned by the
    /// simulation, with the layouts of [`ClothBuffers`]; the renderer keeps the handles and
    /// binds them, so the positions are read on the GPU and never pass through the CPU.
    /// Call again only when a buffer is replaced or the index count changes. Opaque and
    /// two-sided, drawn after the body, never mirrored. While a garment with triangles is
    /// set, the pieces and the lines are not drawn (M4-T25): they lie on the working
    /// surface (form and ease), which the garment, resting on the skin, does not cover.
    ///
    /// # Panics
    ///
    /// If a buffer lacks its draw usage, the index count is not whole triangles or the
    /// index buffer is too small.
    fn set_cloth(&mut self, cloth: Option<ClothBuffers>);

    /// Colours of the two sides of the garment (and, from T25, its sheen). Writes a uniform
    /// when the style changes; [`ClothStyle::default`] at creation.
    fn set_cloth_style(&mut self, style: ClothStyle);

    /// The pieces of the garment shown apart: the selected one and the one under the pointer,
    /// tinted (M4-b M4). Writes a uniform when they change, and says whether they did;
    /// [`ClothMarks::default`] (none) at creation.
    fn set_cloth_marks(&mut self, marks: ClothMarks) -> bool;

    /// The body mesh to draw, or `None` for no body. The renderer keeps the handles: the
    /// caller rewrites the buffers in place with `queue.write_buffer` and calls this again
    /// only when it replaces a buffer or the index count changes.
    ///
    /// # Panics
    ///
    /// If a buffer lacks its draw usage or the index buffer is too small.
    fn set_body(&mut self, body: Option<BodyBuffers>);

    /// The shell of the ease, or `None` for none (M4-T33): the working surface (form, or
    /// skin, with the ease) around the body set by [`set_body`](Self::set_body), which is
    /// then the surface under the ease. Drawn after the body and before the pieces and the
    /// lines, translucent, front faces only, writing depth: what lies on the working surface
    /// stays on top of it and hidden behind it. Not drawn while a garment is drawn, never
    /// mirrored. Like [`set_body`](Self::set_body), call again only when a buffer or the
    /// index count changes.
    ///
    /// # Panics
    ///
    /// If a buffer lacks its draw usage or the index buffer is too small.
    fn set_body_shell(&mut self, shell: Option<BodyBuffers>);

    /// The pattern pieces to draw over the body and under the lines, or `None` for no
    /// pieces; like [`set_body`](Self::set_body), call again only when a buffer or the index
    /// count changes. Translucent: depth-tested against the body, never written to depth.
    ///
    /// # Panics
    ///
    /// If a buffer lacks its draw usage or the index buffer is too small.
    fn set_pieces(&mut self, pieces: Option<PieceBuffers>);

    /// The line instances to draw over the body and the pieces, or `None` for no lines; like
    /// [`set_body`](Self::set_body), call again only when the buffer or the count changes.
    ///
    /// # Panics
    ///
    /// If the buffer lacks `VERTEX` usage or holds fewer than `count` instances.
    fn set_lines(&mut self, lines: Option<LineBuffers>);

    /// With `on`, lines and pieces are drawn a second time reflected about the body's
    /// mid-plane `x = 0` (D15; [`MIRROR_TINT`] lighter), in the same `main` pass and from the
    /// same buffers: the reflected half of a symmetric garment (M3-T12). The body is never
    /// reflected, nor the first line instances set by
    /// [`set_unmirrored_lines`](Self::set_unmirrored_lines). Off at creation.
    fn set_mirror(&mut self, on: bool);

    /// The first `count` line instances are drawn once, never reflected: the body references
    /// and the ring of the measurement, symmetric already, at the head of the draw list.
    /// Clamped to the line count when drawn; 0 at creation.
    fn set_unmirrored_lines(&mut self, count: u32);

    /// The same for the last `count` line instances, drawn over all the others: the sliders of
    /// the zips, there once in a garment drawn on one half (M8-T10). 0 at creation.
    fn set_unmirrored_tail(&mut self, count: u32);
}

/// While a garment is drawn, the body is drawn this much further from the eye along each eye
/// ray, mm (M4-T25): the same pixels, a farther depth. The garment collides with a field of the
/// skin sampled every 6 mm (D67, D91), and a detail of the skin narrower than a cell is not
/// seen by it: a nipple stands up to 5.5 mm through the fabric (measured on the golden at 38,
/// `tests/cloth_pixels.rs`). Pushed back by one cell, what the field cannot see is not drawn
/// either. Where the skin truly is in front of a garment (an arm before a bodice) it stands
/// centimetres in front; where a hand touches the fabric, the fabric covers up to this much of it.
pub const BODY_DEPTH_UNDER_CLOTH_MM: f32 = 6.0;

/// How far the colour of the reflected half moves towards white (linear RGB, M3-T12).
pub const MIRROR_TINT: f32 = 0.4;

/// The `Globals` uniform of `body.wgsl`, `pieces.wgsl` and `lines.wgsl` (D25), 192 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    view_proj: [f32; 16],
    view: [f32; 16],
    eye: [f32; 3],
    /// 0 for the drawn half, [`MIRROR_TINT`] for the reflected one (M3-T12).
    mirror_tint: f32,
    viewport_px: [f32; 2],
    px_scale: f32,
    line_bias_mm: f32,
    light_dir: [f32; 3],
    /// How far the body is pushed back along the eye rays, mm: [`BODY_DEPTH_UNDER_CLOTH_MM`]
    /// while a garment is drawn, 0 otherwise (M4-T25).
    body_depth_mm: f32,
    body_color: [f32; 4],
}

const GLOBALS_SIZE: u64 = size_of::<Globals>() as u64;
const _: () = assert!(GLOBALS_SIZE == 192);

impl Globals {
    fn from_input(input: &FrameInput, body_depth_mm: f32) -> Self {
        Self {
            view_proj: input.view_proj().to_cols_array(),
            view: input.view.to_cols_array(),
            eye: input.eye.to_array(),
            mirror_tint: 0.0,
            viewport_px: input.viewport_px,
            px_scale: input.px_scale,
            line_bias_mm: input.line_bias_mm,
            light_dir: input.light_dir.normalize_or_zero().to_array(),
            body_depth_mm,
            body_color: input.body_color,
        }
    }

    /// The globals of the reflected half: the reflection `S` about `x = 0` applied before
    /// the view (`view_proj · S`, `view · S`), and `eye` and `light_dir` reflected, so that
    /// the shaders, working on the unreflected points, bias towards the eye and light the
    /// reflected surface (`(S n)·l = n·(S l)`, the same for `v`).
    fn mirrored(self) -> Self {
        let s = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
        let reflect = |[x, y, z]: [f32; 3]| [-x, y, z];
        Self {
            view_proj: (Mat4::from_cols_array(&self.view_proj) * s).to_cols_array(),
            view: (Mat4::from_cols_array(&self.view) * s).to_cols_array(),
            eye: reflect(self.eye),
            mirror_tint: MIRROR_TINT,
            light_dir: reflect(self.light_dir),
            ..self
        }
    }
}

/// Room for two [`Globals`] in one uniform buffer: the second, for the reflected half,
/// starts at the device's uniform offset alignment, which WebGPU caps at 256 bytes.
const MAX_MIRROR_OFFSET: usize = 256;

/// The uniform buffer of [`Globals`] and its bind group, rewritten only when it changes.
///
/// The buffer holds a second `Globals` at `mirror_offset`, bound by `mirrored_bind_group`,
/// for the reflected half (M3-T12); it is written, in the same `write_buffer`, only while
/// the mirror is on.
struct GlobalsUniform {
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    mirrored_bind_group: wgpu::BindGroup,
    mirror_offset: usize,
    /// The globals last written, and whether the mirrored ones were written with them.
    uploaded: Option<(Globals, bool)>,
}

impl GlobalsUniform {
    /// The uniform, the layout of its bind group (group 0 of every scene pipeline) and the
    /// pipeline layout of the passes that bind only it.
    fn new(device: &wgpu::Device) -> (Self, wgpu::BindGroupLayout, wgpu::PipelineLayout) {
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mou.globals"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(GLOBALS_SIZE),
                },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mou.scene"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let alignment = device.limits().min_uniform_buffer_offset_alignment as usize;
        let mirror_offset = (size_of::<Globals>()).next_multiple_of(alignment.max(1));
        assert!(
            mirror_offset <= MAX_MIRROR_OFFSET,
            "uniform offset alignment {alignment} above the WebGPU maximum"
        );
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mou.globals"),
            size: mirror_offset as u64 + GLOBALS_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = |label, offset: usize| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &bind_group_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &buffer,
                        offset: offset as u64,
                        size: wgpu::BufferSize::new(GLOBALS_SIZE),
                    }),
                }],
            })
        };
        let uniform = Self {
            bind_group: bind_group("mou.globals", 0),
            mirrored_bind_group: bind_group("mou.globals.mirrored", mirror_offset),
            buffer,
            mirror_offset,
            uploaded: None,
        };
        (uniform, bind_group_layout, layout)
    }

    /// Writes the globals of `input`, and with `mirror` the mirrored ones too, when they
    /// differ from the last written: one `write_buffer` either way, from the stack. `worn`:
    /// a garment is drawn.
    fn prepare(&mut self, queue: &wgpu::Queue, input: &FrameInput, mirror: bool, worn: bool) {
        let depth = if worn { BODY_DEPTH_UNDER_CLOTH_MM } else { 0.0 };
        let globals = Globals::from_input(input, depth);
        if self.uploaded == Some((globals, mirror)) {
            return;
        }
        if mirror {
            let mut bytes = [0u8; MAX_MIRROR_OFFSET + size_of::<Globals>()];
            let at = self.mirror_offset;
            bytes[..size_of::<Globals>()].copy_from_slice(bytemuck::bytes_of(&globals));
            bytes[at..at + size_of::<Globals>()]
                .copy_from_slice(bytemuck::bytes_of(&globals.mirrored()));
            queue.write_buffer(&self.buffer, 0, &bytes[..at + size_of::<Globals>()]);
        } else {
            queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&globals));
        }
        self.uploaded = Some((globals, mirror));
    }
}

/// The wgpu renderer of the application.
///
/// One `main` pass (D25): it clears a multisample colour and depth target, draws the body,
/// then the cloth (M4-T08), then the shell of the ease (M4-T33), then the pieces, then the
/// lines, and resolves into the frame's view.
/// With a garment, nothing after it (M4-T25). With none set it
/// only clears. With the mirror on (M3-T12) the reflected pieces and lines go between the
/// pieces and the lines: every line stays over every piece, and the drawn lines over their
/// reflection where they meet on the mid-plane (a node on the centre).
pub struct WgpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    size: PhysicalSize,
    targets: SceneTargets,
    globals: GlobalsUniform,
    body: BodyPass,
    cloth: ClothPass,
    pieces: PiecePass,
    lines: LinePass,
    mirror: bool,
    /// Line instances never reflected ([`Renderer::set_unmirrored_lines`]).
    unmirrored_lines: u32,
    /// The same at the end of the list ([`Renderer::set_unmirrored_tail`]).
    unmirrored_tail: u32,
}

impl WgpuRenderer {
    /// Builds the pipelines for views of `target_format` (an sRGB format, D6), with
    /// [`MSAA_SAMPLES`](crate::MSAA_SAMPLES) samples if the adapter supports them for that
    /// format, 1 otherwise.
    pub fn new(gpu: &Gpu, target_format: wgpu::TextureFormat, size: PhysicalSize) -> Self {
        debug_assert!(
            target_format.is_srgb(),
            "the render target view must be sRGB (D6), got {target_format:?}"
        );
        let device = &gpu.device;
        let samples = sample_count(&gpu.adapter, target_format);
        let (globals, globals_layout, layout) = GlobalsUniform::new(device);
        Self {
            device: device.clone(),
            queue: gpu.queue.clone(),
            size,
            targets: SceneTargets::new(device, target_format, samples, size),
            globals,
            body: BodyPass::new(device, &layout, target_format, samples),
            cloth: ClothPass::new(device, &gpu.queue, &globals_layout, target_format, samples),
            pieces: PiecePass::new(device, &layout, target_format, samples),
            lines: LinePass::new(device, &layout, target_format, samples),
            mirror: false,
            unmirrored_lines: 0,
            unmirrored_tail: 0,
        }
    }

    pub fn size(&self) -> PhysicalSize {
        self.size
    }

    /// The garment buffers last given to [`Renderer::set_cloth`].
    pub fn cloth(&self) -> Option<&ClothBuffers> {
        self.cloth.buffers()
    }

    /// The shell last given to [`Renderer::set_body_shell`].
    pub fn body_shell(&self) -> Option<&BodyBuffers> {
        self.body.shell()
    }

    /// The style last given to [`Renderer::set_cloth_style`].
    pub fn cloth_style(&self) -> ClothStyle {
        self.cloth.style()
    }

    /// The marks last given to [`Renderer::set_cloth_marks`].
    pub fn cloth_marks(&self) -> ClothMarks {
        self.cloth.marks()
    }

    /// Samples per pixel of the `main` pass: 4, or 1 where the target format cannot be
    /// multisampled.
    pub fn sample_count(&self) -> u32 {
        self.targets.samples()
    }
}

/// Depth clear value: the far plane of reversed depth (D15).
const DEPTH_CLEAR: f32 = 0.0;

fn clear_color(input: &FrameInput) -> wgpu::Color {
    let [r, g, b, a] = input.clear_color.map(f64::from);
    wgpu::Color { r, g, b, a }
}

impl Renderer for WgpuRenderer {
    fn resize(&mut self, size: PhysicalSize) {
        if size != self.size {
            self.size = size;
            self.targets.resize(&self.device, size);
        }
    }

    fn set_cloth(&mut self, cloth: Option<ClothBuffers>) {
        self.cloth.set(cloth);
    }

    fn set_cloth_style(&mut self, style: ClothStyle) {
        self.cloth.set_style(&self.queue, style);
    }

    fn set_cloth_marks(&mut self, marks: ClothMarks) -> bool {
        self.cloth.set_marks(&self.queue, marks)
    }

    fn set_body(&mut self, body: Option<BodyBuffers>) {
        self.body.set(body);
    }

    fn set_body_shell(&mut self, shell: Option<BodyBuffers>) {
        self.body.set_shell(shell);
    }

    fn set_pieces(&mut self, pieces: Option<PieceBuffers>) {
        self.pieces.set(pieces);
    }

    fn set_lines(&mut self, lines: Option<LineBuffers>) {
        self.lines.set(lines);
    }

    fn set_mirror(&mut self, on: bool) {
        self.mirror = on;
    }

    fn set_unmirrored_lines(&mut self, count: u32) {
        self.unmirrored_lines = count;
    }

    fn set_unmirrored_tail(&mut self, count: u32) {
        self.unmirrored_tail = count;
    }

    fn render(&mut self, cx: &mut FrameCx<'_>, input: &FrameInput) {
        let _span = tracing::info_span!("render.main").entered();
        if self.size.is_empty() {
            return;
        }
        let Some(attachments) = self.targets.attachments(cx.target) else {
            return;
        };
        self.globals
            .prepare(&self.queue, input, self.mirror, self.cloth.drawn());

        // The multisample colour is only needed until it is resolved.
        let color_store = if attachments.resolve.is_some() {
            wgpu::StoreOp::Discard
        } else {
            wgpu::StoreOp::Store
        };
        let timestamp_writes = cx.timers.render_pass("main");
        let mut pass = cx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("main"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: attachments.color,
                depth_slice: None,
                resolve_target: attachments.resolve,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear_color(input)),
                    store: color_store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: attachments.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(DEPTH_CLEAR),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.globals.bind_group, &[]);
        self.body.draw(&mut pass);
        if self.cloth.draw(&mut pass) {
            // The garment hides the pieces and the lines: they lie on the working surface,
            // which floats over the skin the garment rests on (M4-T25).
            return;
        }
        // Over the body, under what lies on the working surface (M4-T33).
        self.body.draw_shell(&mut pass);
        let pieces = self.pieces.draw(&mut pass);
        if self.mirror {
            // The reflected half reuses what the drawn half bound: a bind group, a pipeline
            // and two draw calls more, no buffer bound twice (wgpu allocates per command).
            pass.set_bind_group(0, &self.globals.mirrored_bind_group, &[]);
            if pieces {
                self.pieces.redraw_mirrored(&mut pass);
            }
            let lines = self
                .lines
                .draw(&mut pass, self.unmirrored_lines, self.unmirrored_tail);
            pass.set_bind_group(0, &self.globals.bind_group, &[]);
            if lines {
                self.lines.redraw(&mut pass, 0, 0);
            }
        } else {
            self.lines.draw(&mut pass, 0, 0);
        }
    }
}
