//! Shared GPU context: one adapter, device and queue for simulation and rendering (D4).

use thiserror::Error;

/// Features and limits to ask the adapter for.
#[derive(Clone, Debug)]
pub struct GpuRequest {
    /// Features the device must have; the request fails without them.
    pub required: wgpu::Features,
    /// Features enabled only when the adapter offers them.
    pub optional: wgpu::Features,
    /// Limits the device must support.
    pub limits: wgpu::Limits,
}

impl Default for GpuRequest {
    fn default() -> Self {
        Self {
            required: wgpu::Features::empty(),
            optional: wgpu::Features::TIMESTAMP_QUERY,
            limits: wgpu::Limits::default(),
        }
    }
}

/// What the device turned out to support.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuCaps {
    /// `TIMESTAMP_QUERY` is enabled on the device.
    pub timestamp_query: bool,
    /// Backend of the adapter.
    pub backend: wgpu::Backend,
    /// Human-readable adapter name, as reported by the driver.
    pub adapter_name: String,
}

/// Why a [`Gpu`], or a surface presenting with it, could not be created.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum GpuError {
    /// No adapter matched the request (no GPU, or no WebGPU in the browser).
    #[error("no compatible GPU adapter found")]
    NoAdapter,
    /// The adapter refused the device request.
    #[error("GPU device request failed: {0}")]
    DeviceRequest(String),
    /// The adapter cannot present to the surface (no supported format).
    #[error("the GPU adapter cannot present to this surface")]
    SurfaceUnsupported,
}

/// The one GPU context of the application.
///
/// All fields are reference-counted wgpu handles: cloning is cheap and every clone
/// talks to the same device.
#[derive(Clone, Debug)]
pub struct Gpu {
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub caps: GpuCaps,
}

impl Gpu {
    /// Picks an adapter (compatible with `surface`, if given) and creates the device.
    ///
    /// Features in `req.optional` are requested only when the adapter offers them.
    ///
    /// # Errors
    ///
    /// [`GpuError::NoAdapter`] when no adapter is available, [`GpuError::DeviceRequest`]
    /// when the adapter lacks a required feature or limit.
    pub async fn request(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        req: &GpuRequest,
    ) -> Result<Self, GpuError> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: surface,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|_| GpuError::NoAdapter)?;

        let features = req.required | (req.optional & adapter.features());
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("mou.device"),
                required_features: features,
                required_limits: req.limits.clone(),
                ..Default::default()
            })
            .await
            .map_err(|e| GpuError::DeviceRequest(e.to_string()))?;

        let info = adapter.get_info();
        let caps = GpuCaps {
            timestamp_query: device.features().contains(wgpu::Features::TIMESTAMP_QUERY),
            backend: info.backend,
            adapter_name: info.name,
        };
        tracing::info!(
            adapter = %caps.adapter_name,
            backend = ?caps.backend,
            timestamp_query = caps.timestamp_query,
            "GPU ready"
        );
        Ok(Self {
            adapter,
            device,
            queue,
            caps,
        })
    }
}
