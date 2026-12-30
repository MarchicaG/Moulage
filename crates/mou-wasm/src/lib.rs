//! WebAssembly bridge to the core (D12).
//!
//! JavaScript sees one class, [`MouApp`]. Commands go in as JSON and are only queued
//! (`dispatch` returns nothing); JavaScript drives the frame from `requestAnimationFrame` and
//! receives at most one `UiUpdate` JSON per frame (D7, D8). The polylines of the pattern table
//! travel on a binary channel, `patternGeometry()`, copied only when their revision changes
//! (D40); the PDF of a print on a second one, `takeExport()`, once per export; the project
//! file on a third, `takeDocument()`, once per save (D47).
//!
//! GPU failures after startup: a lost device or canvas surface arrives as `system.gpuStatus`
//! in the update (the core keeps running, nothing is drawn). Uncaptured GPU errors are logged
//! and counted (`gpuErrors()`). A panic aborts the module: `frame` throws, and from
//! then on every method of the object throws too; the page has to be reloaded.
//!
//! Build: `node scripts/build-wasm.mjs` (`cargo build` → `wasm-bindgen --target web` →
//! `wasm-opt`), output in `apps/web/src/wasm/`.
#![cfg(target_arch = "wasm32")]
#![forbid(unsafe_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

#[cfg(feature = "measure")]
use mou_core::SOLVE_PASS;
use mou_core::{App, InitFailure, InitFailureKind};
use mou_render::wgpu;
use mou_render::{FrameTarget, Gpu, GpuRequest, PhysicalSize, SurfacePresenter};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    /// `performance.now()`: available on the main thread and in workers.
    #[wasm_bindgen(js_namespace = performance, js_name = now)]
    fn performance_now() -> f64;

    /// `console.error(message)`, for GPU errors in builds without the devtools subscriber.
    #[cfg(not(feature = "devtools-spans"))]
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(message: &str);
}

/// Runs once when the module is instantiated: panic hook and, in development builds, the
/// `tracing` subscriber that turns spans into `performance.measure` entries and events into
/// console messages (R4).
#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    #[cfg(feature = "devtools-spans")]
    init_devtools_tracing();
}

#[cfg(feature = "devtools-spans")]
fn init_devtools_tracing() {
    use tracing_subscriber::layer::SubscriberExt;
    let fmt = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        // `std::time` panics in the browser.
        .without_time()
        .with_writer(tracing_web::MakeWebConsoleWriter::new());
    let subscriber = tracing_subscriber::registry()
        .with(fmt)
        .with(tracing_web::performance_layer());
    if tracing::subscriber::set_global_default(subscriber).is_err() {
        tracing::warn!("a tracing subscriber is already installed");
    }
}

/// The core running in the page, drawing into one canvas.
#[wasm_bindgen]
pub struct MouApp {
    app: App,
    /// Uncaptured GPU errors since startup, counted by the device's error handler.
    gpu_errors: Arc<AtomicU32>,
}

#[wasm_bindgen]
impl MouApp {
    /// Creates the WebGPU instance, the surface of `canvas`, the device and the core.
    /// The initial size is the canvas's current `width` × `height` in device pixels.
    ///
    /// # Errors
    ///
    /// The JSON of an `InitFailure`: `noWebGpu` when the browser has no `navigator.gpu` or the
    /// canvas refuses a WebGPU context, `noAdapter` or `deviceRequest` when the GPU request fails.
    pub async fn create(canvas: web_sys::HtmlCanvasElement) -> Result<MouApp, JsValue> {
        Self::try_create(canvas)
            .await
            .map_err(|failure| JsValue::from_str(&failure.to_json()))
    }

    async fn try_create(canvas: web_sys::HtmlCanvasElement) -> Result<MouApp, InitFailure> {
        if !has_navigator_gpu() {
            return Err(InitFailure::new(
                InitFailureKind::NoWebGpu,
                "navigator.gpu is undefined (no WebGPU, or not a secure context)",
            ));
        }
        let size = PhysicalSize::new(canvas.width(), canvas.height());
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::BROWSER_WEBGPU;
        let instance = wgpu::Instance::new(desc);
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|err| {
                InitFailure::new(
                    InitFailureKind::NoWebGpu,
                    format!("canvas refused a WebGPU context: {err}"),
                )
            })?;
        let gpu = Gpu::request(&instance, Some(&surface), &GpuRequest::default()).await?;
        let gpu_errors = Arc::new(AtomicU32::new(0));
        let counter = Arc::clone(&gpu_errors);
        gpu.device
            .on_uncaptured_error(Arc::new(move |err: wgpu::Error| {
                // Saturating: at `u32::MAX` the update is refused and the count stays.
                let _ =
                    counter.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1));
                report_gpu_error(&err);
            }));

        let presenter = SurfacePresenter::new(&gpu, surface, size)?;
        let mut app = App::new(gpu, FrameTarget::Surface(presenter), size);
        app.set_clock(performance_now);
        Ok(MouApp { app, gpu_errors })
    }

    /// Queues a `Command` given as JSON. Never returns a result: a malformed command becomes
    /// a `rejected` event in the next update (D7).
    pub fn dispatch(&mut self, command_json: &str) {
        self.app.engine_mut().submit_json(command_json);
    }

    /// New canvas size in device pixels and the device pixel ratio. The surface is
    /// reconfigured (which also sets the canvas `width` and `height`) and the next frame redraws.
    pub fn resize(&mut self, width_px: u32, height_px: u32, scale: f32) {
        self.app
            .resize(PhysicalSize::new(width_px, height_px), scale);
    }

    /// Runs one frame; call it from `requestAnimationFrame` with its timestamp. Returns the
    /// `UiUpdate` JSON of this frame, or `undefined` when nothing changed.
    ///
    /// The JS string is decoded straight from the engine's reused buffer: no Rust `String`
    /// per frame (review M1-1, m1).
    pub fn frame(&mut self, now_ms: f64) -> Option<js_sys::JsString> {
        self.app
            .frame(now_ms)
            .update_json
            .map(js_sys::JsString::from)
    }

    /// A copy of the geometry buffer of the table (D40): `x, y` pairs in mm, which the
    /// `Span`s of the `pattern` section index (point `i` at `2i`, `2i + 1`). Read it after
    /// `frame`, and only when an update brings a `pattern.revision` different from the one
    /// of the last copy: until then the buffer does not change. One copy into a new JS array
    /// per change, no Rust allocation; a view on the WASM memory would need `unsafe` here and
    /// would be detached whenever the memory grows.
    #[wasm_bindgen(js_name = patternGeometry)]
    pub fn pattern_geometry(&self) -> js_sys::Float32Array {
        js_sys::Float32Array::from(self.app.engine().pattern_geometry())
    }

    /// The PDF of the last `exportPdf`, announced by the event `exportReady` (D40, second
    /// binary channel), and released: a second call gives an empty array until the next
    /// export. One copy into a new JS array; the Rust buffer is freed here, so nothing of it
    /// stays in the memory of the frames that follow.
    #[wasm_bindgen(js_name = takeExport)]
    pub fn take_export(&mut self) -> js_sys::Uint8Array {
        let bytes = self.app.engine_mut().take_export();
        js_sys::Uint8Array::from(bytes.as_slice())
    }

    /// The project file of the last `saveDocument` (`name.mou.json`), announced by the event
    /// `documentReady`, and released: a second call gives an empty string until the next
    /// save. One copy into a JS string; the Rust buffer is freed here.
    #[wasm_bindgen(js_name = takeDocument)]
    pub fn take_document(&mut self) -> String {
        self.app.engine_mut().take_document()
    }

    /// The next update carries every state section: for a UI that lost or reset its state.
    #[wasm_bindgen(js_name = requestFullUpdate)]
    pub fn request_full_update(&mut self) {
        self.app.engine_mut().mark_all_dirty();
    }

    /// Frames drawn and presented since startup (saturating). A frame with nothing to draw,
    /// or skipped by the surface, does not count. For smoke tests and diagnostics.
    #[wasm_bindgen(js_name = renderedFrames)]
    pub fn rendered_frames(&self) -> u32 {
        self.app.rendered_frames()
    }

    /// GPU errors not caught by an error scope since startup (validation, out of memory,
    /// internal), saturating. Each is also logged to the console. They arrive asynchronously:
    /// read the count a few frames after the work that could fail. Not counted: device loss,
    /// which is `system.gpuStatus`.
    #[wasm_bindgen(js_name = gpuErrors)]
    pub fn gpu_errors(&self) -> u32 {
        self.gpu_errors.load(Ordering::Relaxed)
    }
}

/// **Measurement only**: the hooks of `npm run measure:fall` (`apps/web/e2e/fallMeasure.spec.ts`),
/// built only with the feature `measure` (`MOU_MEASURE=1` for `scripts/build-wasm.mjs`). The
/// module of the product has none of them (M4-1 review m5, M5-T12): a page opened with
/// `?e2e=1` cannot change the substeps, the speed or the step of the cloth.
#[cfg(feature = "measure")]
#[wasm_bindgen]
impl MouApp {
    /// **Measurement only** (M4-T16b, D86), reached by the e2e hook and not by the typed
    /// protocol of the UI: the substeps and link passes of a step of the fall, in place of
    /// those of the product, and the speed of the fall (`App::set_drape_speed`, 1/4 to 4).
    /// From the next step.
    #[wasm_bindgen(js_name = measureDrape)]
    pub fn measure_drape(&mut self, substeps: u32, link_passes: u32, speed: f32) {
        self.app.set_drape_passes(substeps, link_passes);
        self.app.set_drape_speed(speed);
    }

    /// **Measurement only** (M4-T28), as [`MouApp::measure_drape`]: the step of the cloth, mm,
    /// in place of the product's (D77). The garment is meshed and posed anew.
    #[wasm_bindgen(js_name = measureStep)]
    pub fn measure_step(&mut self, mm: f64) {
        self.app.engine_mut().set_drape_step_mm(mm);
    }

    /// **Measurement only**: GPU timings even with the performance overlay off.
    #[wasm_bindgen(js_name = setGpuTiming)]
    pub fn set_gpu_timing(&mut self, on: bool) {
        self.app.set_gpu_timing(on);
    }

    /// **Measurement only**: writes into `out` (at least [`FALL_SAMPLE_LEN`] numbers) the
    /// steps of the garment since its pose, the step it came to rest at (−1 if not yet), the
    /// serial of the latest GPU reading (−1 if none), and in that reading the `sim.solve`
    /// passes summed, their count and all the passes summed (ms). Nothing is allocated.
    #[wasm_bindgen(js_name = fallSample)]
    pub fn fall_sample(&self, out: &mut [f64]) {
        let Some(out) = out.get_mut(..FALL_SAMPLE_LEN) else {
            return;
        };
        let (steps, rest_at) = self.app.cloth_steps();
        let timings = self.app.pass_timings();
        let solve = timings.iter().filter(|t| t.label == SOLVE_PASS);
        #[allow(clippy::cast_precision_loss)] // serials stay far below 2^52
        let serial = self.app.pass_timings_serial().map_or(-1.0, |s| s as f64);
        out.copy_from_slice(&[
            f64::from(steps),
            rest_at.map_or(-1.0, f64::from),
            serial,
            solve.clone().map(|t| f64::from(t.gpu_ms)).sum(),
            f64::from(u32::try_from(solve.count()).unwrap_or(u32::MAX)),
            timings.iter().map(|t| f64::from(t.gpu_ms)).sum(),
        ]);
    }
}

/// Numbers written by [`MouApp::fall_sample`].
#[cfg(feature = "measure")]
const FALL_SAMPLE_LEN: usize = 6;

/// `true` if `navigator.gpu` exists. Read through `Reflect` to avoid extra `web-sys` features.
fn has_navigator_gpu() -> bool {
    let global = js_sys::global();
    js_sys::Reflect::get(&global, &JsValue::from_str("navigator"))
        .ok()
        .filter(JsValue::is_object)
        .and_then(|navigator| js_sys::Reflect::get(&navigator, &JsValue::from_str("gpu")).ok())
        .is_some_and(|gpu| !gpu.is_undefined() && !gpu.is_null())
}

/// Device errors not caught by an error scope. Without a handler wgpu would panic.
fn report_gpu_error(err: &wgpu::Error) {
    tracing::error!(%err, "uncaptured GPU error");
    #[cfg(not(feature = "devtools-spans"))]
    console_error(&format!("uncaptured GPU error: {err}"));
}
