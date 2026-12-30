//! Names of the frame spans and native telemetry setup (R4).
//!
//! Every phase of the frame runs inside a `tracing` span with one of these names. Natively,
//! with the `tracy` feature, [`init_native`] sends them to Tracy (GUI v0.14.1); in the browser
//! `mou-wasm` turns them into `performance.measure` entries.

/// The whole frame.
pub const SPAN_FRAME: &str = "frame";
/// Applying the queued commands.
pub const SPAN_COMMANDS: &str = "frame.commands";
/// Recomputing derived data through the incremental graph (empty in M0).
pub const SPAN_GRAPH: &str = "frame.graph";
/// The simulation of the garment: its passes recorded (M4).
pub const SPAN_SIM: &str = "frame.sim";
/// Inside [`SPAN_SIM`]: recording the compute passes of the garment, in the frames that run
/// them (plan M4, §5 rule 5).
pub const SPAN_SIM_ENCODE: &str = "sim.encode";
/// Acquiring the target, recording the passes and submitting.
pub const SPAN_RENDER: &str = "frame.render";
/// Presenting the frame and starting the GPU timer readback.
pub const SPAN_PRESENT: &str = "frame.present";
/// Refreshing the perf section and serializing the UI update.
pub const SPAN_UI_UPDATE: &str = "frame.ui_update";

/// Frame phase spans, in the order they run.
pub const FRAME_SPANS: [&str; 7] = [
    SPAN_FRAME,
    SPAN_COMMANDS,
    SPAN_GRAPH,
    SPAN_SIM,
    SPAN_RENDER,
    SPAN_PRESENT,
    SPAN_UI_UPDATE,
];

/// Installs the native telemetry subscriber: with the `tracy` feature a Tracy layer,
/// otherwise nothing. Does nothing if a global subscriber is already set.
pub fn init_native() {
    #[cfg(feature = "tracy")]
    {
        use tracing_subscriber::layer::SubscriberExt;
        let subscriber = tracing_subscriber::registry().with(tracing_tracy::TracyLayer::default());
        if tracing::subscriber::set_global_default(subscriber).is_err() {
            tracing::warn!("a tracing subscriber is already installed: Tracy layer not added");
        }
    }
}
