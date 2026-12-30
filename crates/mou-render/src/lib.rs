//! wgpu renderer of Moulage digitale.
//!
//! [`Gpu`] is the single GPU context shared with the simulation (D4); renderers
//! implement [`Renderer`] and draw into the view they receive in [`FrameCx`] (D5).
//! Colours are linear; targets are sRGB views (D6).
//!
//! The `main` pass (D25) draws the body ([`BodyBuffers`]), the garment ([`ClothBuffers`],
//! M4-T08), the pattern pieces ([`PieceBuffers`]) and then the lines ([`LineBuffers`] of [`LineInstance`]) with [`MSAA_SAMPLES`] samples and reversed depth
//! ([`DEPTH_FORMAT`]), and resolves into the view of the frame.

pub use wgpu;

mod band;
mod body;
mod buttons;
mod cloth;
mod collar;
mod gpu;
mod lines;
mod offscreen;
mod pieces;
mod renderer;
mod scene_targets;
mod target;
mod timers;
mod zip;

pub use band::{BandColumn, BandHead, BandStyle, ClothBandBuffer, ClothBands, ClothSkin};
pub use body::{
    BodyBuffers, INDEX_BUFFER_USAGES, NORMAL_BUFFER_USAGES, NORMAL_STRIDE, POSITION_BUFFER_USAGES,
    POSITION_STRIDE,
};
pub use buttons::{ClothButton, ClothButtonBuffer, ClothButtons, RibbonVertex};
pub use cloth::{
    CLOTH_AROUND_NONE, CLOTH_CLOSING_USAGES, CLOTH_INDEX_USAGES, CLOTH_LIFT_EDGE_MM,
    CLOTH_LIFT_EDGE_WIDTH_MM, CLOTH_LIFT_MM, CLOTH_NORMAL_STRIDE, CLOTH_NORMAL_USAGES,
    CLOTH_POSITION_USAGES, CLOTH_REST_STRIDE, CLOTH_REST_USAGES, CLOTH_TRIM_REACH_MM,
    CLOTH_TRIM_STRIDE, CLOTH_TRIM_USAGES, ClothAround, ClothBuffers, ClothMark, ClothMarks,
    ClothRest, ClothStyle, ClothTrim, ClothTrimBuffer, DEFAULT_CLOTH_BACK_LINEAR,
    DEFAULT_CLOTH_FACE_LINEAR, SMOOTH_PATCH, TrimStyle, Weave,
};
pub use collar::{
    ClothCollarBuffer, ClothCollars, CollarColumn, CollarData, CollarGuide, CollarHead, CollarPoint,
};
pub use gpu::{Gpu, GpuCaps, GpuError, GpuRequest};
pub use lines::{LINE_BUFFER_USAGES, LINE_INSTANCE_SIZE, LineBuffers, LineInstance};
#[cfg(feature = "test-util")]
pub use offscreen::SkipHandle;
pub use offscreen::{OFFSCREEN_FORMAT, OffscreenTarget, ReadbackError};
pub use pieces::{PIECE_ATTRIBUTE_USAGES, PIECE_COLOR_STRIDE, PieceBuffers};
pub use renderer::{
    BACKGROUND_COLOR_LINEAR, BODY_DEPTH_UNDER_CLOTH_MM, DEFAULT_BODY_COLOR_LINEAR,
    DEFAULT_LIGHT_DIR, DEFAULT_LINE_BIAS_MM, FrameCx, FrameInput, MIRROR_TINT, PhysicalSize,
    Renderer, WgpuRenderer,
};
pub use scene_targets::{DEPTH_FORMAT, MSAA_SAMPLES};
pub use target::{AcquiredFrame, FrameTarget, SURFACE_VALIDATION_LIMIT, SurfacePresenter};
pub use timers::{GpuTimers, MAX_TIMED_PASSES, PassTiming, READBACK_RING};
pub use zip::{
    CLOTH_ZIP_OPEN_MM, CLOTH_ZIP_REACH_MM, CLOTH_ZIP_STRIDE, ClothZipBuffer, ClothZipVertex,
    ClothZips, ZipPart, ZipStyle,
};
