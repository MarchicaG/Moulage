//! Startup failures reported to the UI before any engine exists.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Why the core could not start. A key: the UI turns it into text (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum InitFailureKind {
    /// The browser does not expose WebGPU (`navigator.gpu` missing or not a secure context).
    NoWebGpu,
    /// No adapter matched the request.
    NoAdapter,
    /// The adapter refused the device request.
    DeviceRequest,
}

/// Startup failure. `detail` is for developers (logs), not for the user.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InitFailure {
    pub kind: InitFailureKind,
    pub detail: String,
}

impl InitFailure {
    pub fn new(kind: InitFailureKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }

    /// JSON sent across the bridge.
    pub fn to_json(&self) -> String {
        // Serializing a struct of a string enum and a string cannot fail.
        serde_json::to_string(self).unwrap_or_default()
    }
}

#[cfg(feature = "gpu")]
impl From<mou_render::GpuError> for InitFailure {
    fn from(err: mou_render::GpuError) -> Self {
        let kind = match err {
            // An adapter that cannot present to the canvas is, for the user, no usable adapter;
            // `detail` tells the two apart.
            mou_render::GpuError::NoAdapter | mou_render::GpuError::SurfaceUnsupported => {
                InitFailureKind::NoAdapter
            }
            mou_render::GpuError::DeviceRequest(_) => InitFailureKind::DeviceRequest,
        };
        Self::new(kind, err.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_shape() {
        let failure = InitFailure::new(InitFailureKind::NoWebGpu, "navigator.gpu is undefined");
        let json = failure.to_json();
        assert_eq!(
            json,
            r#"{"kind":"noWebGpu","detail":"navigator.gpu is undefined"}"#
        );
        assert_eq!(serde_json::from_str::<InitFailure>(&json).unwrap(), failure);
    }

    #[cfg(feature = "gpu")]
    #[test]
    fn from_gpu_error() {
        let failure = InitFailure::from(mou_render::GpuError::DeviceRequest("limits".into()));
        assert_eq!(failure.kind, InitFailureKind::DeviceRequest);
        assert!(failure.detail.contains("limits"));
        assert_eq!(
            InitFailure::from(mou_render::GpuError::NoAdapter).kind,
            InitFailureKind::NoAdapter
        );
        let surface = InitFailure::from(mou_render::GpuError::SurfaceUnsupported);
        assert_eq!(surface.kind, InitFailureKind::NoAdapter);
        assert!(surface.detail.contains("surface"));
    }
}
