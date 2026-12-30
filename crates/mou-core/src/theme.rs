//! Colours and light of the M1 viewport (D6, D25).
//!
//! Every colour is linear RGB(A): the renderer writes them to an sRGB view, which encodes
//! them. Nothing here is a gamma-encoded value picked on screen.

use glam::{Mat4, Vec3};

/// Background of the viewport: a light cool grey (sRGB about `#e2e6e8`, `--stage` in the CSS), so
/// that the fabric keeps its colour and the interface around it stays quiet.
pub const BACKGROUND: [f32; 4] = [0.76, 0.79, 0.805, 1.0];
/// The body: a light neutral grey with a hint of warmth.
pub const BODY: [f32; 4] = [0.54, 0.53, 0.515, 1.0];
/// Ink of the user's lines.
pub const INK: [f32; 3] = [0.012, 0.012, 0.016];
/// Accent: selection, the line being drawn.
pub const ACCENT: [f32; 3] = [0.95, 0.30, 0.04];
/// Hover: lighter than the accent, thinner in use.
pub const HOVER: [f32; 3] = [1.0, 0.72, 0.30];
/// Reference lines of the body (bust, waist, centre front...).
pub const REFERENCE: [f32; 3] = [0.10, 0.45, 0.80];
/// The reference line lit by the guide (`HighlightReference`): a warm light yellow, apart from
/// the blue of the references and the orange of the accent and the hover.
pub const GUIDE_REFERENCE: [f32; 3] = [1.0, 0.90, 0.35];
/// Its width (three times a reference line) and the wider, faint halo under it, CSS px.
pub const GUIDE_REFERENCE_WIDTH_PX: f32 = 4.5;
pub const GUIDE_HALO_WIDTH_PX: f32 = 11.0;
pub const GUIDE_HALO_ALPHA: f32 = 0.30;
/// Snap target of the line tool: the mark and the reference line it lies on.
pub const SNAP: [f32; 3] = [0.10, 0.85, 0.40];

/// A line that does not cut the body (D31, D41), and the mark where its problem is: a red
/// apart from the orange of the accent and the hover (sRGB about `#e72738`).
pub const WARNING: [f32; 3] = [0.80, 0.02, 0.04];

/// The free end of a line that cuts into a piece (D31, review M2-a m5): on the pattern the cut
/// is a dart ending there (D34). Not a problem, so not the red of [`WARNING`]: a violet apart
/// from the accent, the hover, the references, the guide and the snap (sRGB about `#a03ce6`).
pub const INNER_CUT_END: [f32; 3] = [0.35, 0.045, 0.79];

/// A zip (M8-T10): the stretch of the seam that opens, a band under the line, and its slider.
/// A teal apart from the green of the snap and the blue of the references (sRGB about
/// `#00a99b`); the table draws it in the same colour.
pub const ZIP: [f32; 3] = [0.0, 0.40, 0.33];
pub const ZIP_WIDTH_PX: f32 = 9.0;
/// The slider: a light ring, the disc in [`ZIP`] (larger under the pointer) and a light
/// centre, CSS px.
pub const SLIDER_RING_WIDTH_PX: f32 = 22.0;
pub const SLIDER_WIDTH_PX: f32 = 18.0;
pub const SLIDER_HOVER_WIDTH_PX: f32 = 20.0;
pub const SLIDER_CENTER_WIDTH_PX: f32 = 6.0;

/// Centre of a node disc: lighter than the body, so a node reads on every shade of it.
pub const NODE_CENTER: [f32; 3] = [0.92, 0.92, 0.90];

/// Width of a reference line, CSS px.
pub const REFERENCE_WIDTH_PX: f32 = 1.5;
/// Opacity of the reference lines in the lines mode: present, but under the user's lines.
pub const REFERENCE_ALPHA: f32 = 0.55;
/// Width of the ring of the measurement being touched (`HighlightMeasurement`), CSS px.
pub const HIGHLIGHT_WIDTH_PX: f32 = 3.0;
/// Width of a user's line, CSS px.
pub const LINE_WIDTH_PX: f32 = 2.0;
/// Width of the selected line, CSS px.
pub const SELECTED_WIDTH_PX: f32 = 3.5;
/// Width of a line that does not cut, CSS px: a little wider than the others.
pub const WARNING_WIDTH_PX: f32 = 3.0;
/// The selected line that does not cut: a halo in [`ACCENT`] this wide under it, CSS px.
pub const WARNING_SELECTED_HALO_PX: f32 = 8.0;
/// The mark where the problem of a line is: an outer disc in [`WARNING`] and a light centre,
/// CSS px.
pub const WARNING_MARK_WIDTH_PX: f32 = 13.0;
pub const WARNING_MARK_CENTER_WIDTH_PX: f32 = 5.0;
/// The mark at the free end of a cut into a piece: an outer disc in [`INNER_CUT_END`] and a
/// light centre, a little smaller than the mark of a problem, CSS px.
pub const INNER_CUT_MARK_WIDTH_PX: f32 = 11.0;
pub const INNER_CUT_MARK_CENTER_WIDTH_PX: f32 = 4.0;
/// Width of the line under the hovering pointer, CSS px.
pub const HOVER_WIDTH_PX: f32 = 3.0;
/// Diameter of a node: the outer disc (its border) and the centre drawn over it, CSS px.
pub const NODE_WIDTH_PX: f32 = 9.0;
pub const NODE_CENTER_WIDTH_PX: f32 = 5.5;
/// Diameter of the node under the hovering pointer, CSS px: a little larger, so it reads as
/// something to grab.
pub const NODE_HOVER_WIDTH_PX: f32 = 14.0;
/// The point a snap lands on: an outer disc in [`SNAP`] and a light centre, CSS px.
pub const SNAP_MARK_WIDTH_PX: f32 = 10.0;
pub const SNAP_MARK_CENTER_WIDTH_PX: f32 = 4.0;
/// Width of the reference line a point snaps to, CSS px.
pub const SNAP_LINE_WIDTH_PX: f32 = 2.5;
/// The fringe under a line whose hem is lengthened (D98): short strokes leaving the line
/// downwards, one every [`FRINGE_STEP_MM`] along it, [`FRINGE_LENGTH_MM`] long whatever the
/// drop (the drop is said in words, the length only with the garment worn). Each stroke is
/// the ink of the lines, darker in its upper half and fading in its lower half: the garment
/// goes on below, it does not end there.
pub const FRINGE_STEP_MM: f32 = 25.0;
pub const FRINGE_LENGTH_MM: f32 = 60.0;
pub const FRINGE_WIDTH_PX: f32 = 2.5;
pub const FRINGE_ALPHA: f32 = 0.9;
pub const FRINGE_TAIL_ALPHA: f32 = 0.4;
/// How much a stroke leans out of the working surface, per unit down it: a fall that clears
/// the surface below a convex hip and is not swallowed by a hollow (about 17 degrees).
pub const FRINGE_FLARE: f32 = 0.3;
/// Lines are drawn this far towards the eye (mm, D25).
pub const LINE_BIAS_MM: f32 = 1.0;

/// Opacity of a piece of fabric on the body in the pieces mode (its colour is the piece's,
/// `PieceId::color_linear`).
pub const PIECE_ALPHA: f32 = 0.62;
/// Opacity of the pieces in the other modes: present, fainter, under the lines being drawn
/// (D41).
pub const PIECE_ALPHA_FAINT: f32 = 0.3;
/// Opacity of the piece under the hovering pointer in the pieces mode.
pub const PIECE_ALPHA_HOVER: f32 = 0.75;
/// Opacity of the selected piece in the pieces mode.
pub const PIECE_ALPHA_SELECTED: f32 = 0.85;
/// With the garment drawn the pieces are hidden under it: the selected piece and the one under
/// the pointer take the colour of the piece in the garment, this much (0: the fabric, 1: the
/// colour of the piece). The selected one as opaque as on the body; the one under the pointer
/// lighter, so the two read apart (M4-b M4).
pub const CLOTH_TINT_SELECTED: f32 = PIECE_ALPHA_SELECTED;
pub const CLOTH_TINT_HOVER: f32 = 0.45;
/// Tint of the pieces on the body in the pattern mode, where the flat pattern has more fabric
/// than the body (σ1 > 1: it bunches) and where it has less (σ2 < 1: it pulls). Linear RGB.
pub const TINT_MORE: [f32; 3] = [0.85, 0.05, 0.03];
pub const TINT_LESS: [f32; 3] = [0.02, 0.18, 0.90];
/// Shortfall of the pattern, as a fraction, below which a piece keeps its colour, and from
/// which on it takes the full blue (D45): from one percent to twice `TIGHT_LIMIT` of
/// `mou_pattern::flatten::checks`. Fabric that pulls is a defect: it shows early.
pub const TINT_LESS_FROM: f32 = 0.01;
pub const TINT_LESS_FULL: f32 = 0.08;
/// Slack of the pattern, as a fraction, below which a piece keeps its colour, and from which
/// on it takes the full red (D45): from three percent to twice `LOOSE_LIMIT`. Slack is
/// harmless (a soft fold): it shows less.
pub const TINT_MORE_FROM: f32 = 0.03;
pub const TINT_MORE_FULL: f32 = 0.20;

/// The free region under the pointer in the pieces mode: what a tap turns into fabric.
pub const REGION_HOVER: [f32; 3] = HOVER;
pub const REGION_HOVER_ALPHA: f32 = 0.45;

/// Direction towards the light in view space (x right, y up, z towards the eye): a key light
/// above, slightly to the left of the viewer. It is fixed to the camera, not to the world,
/// so front, back and side views are lit alike.
pub const LIGHT_VIEW: Vec3 = Vec3::new(-0.35, 0.65, 0.7);

/// [`LIGHT_VIEW`] in world space for the camera `view` (world to view, rigid).
#[must_use]
pub fn light_world(view: &Mat4) -> Vec3 {
    // The inverse of a rotation is its transpose.
    let rotation = glam::Mat3::from_mat4(*view);
    (rotation.transpose() * LIGHT_VIEW).normalize_or_zero()
}

/// A linear colour as the straight-alpha `Unorm8x4` of a line instance.
#[must_use]
pub fn unorm(rgb: [f32; 3], alpha: f32) -> [u8; 4] {
    // Clamped to 0..=255 first: the cast cannot truncate or wrap.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    [q(rgb[0]), q(rgb[1]), q(rgb[2]), q(alpha)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_follows_the_camera() {
        // Looking from behind (towards +Z): the light is still on the viewer's side.
        let eye = Vec3::new(0.0, 1000.0, -3000.0);
        let view = glam::camera::rh::view::look_at_mat4(eye, Vec3::new(0.0, 1000.0, 0.0), Vec3::Y);
        let to_eye = (eye - Vec3::new(0.0, 1000.0, 0.0)).normalize();
        assert!(light_world(&view).dot(to_eye) > 0.6);
    }

    #[test]
    fn unorm_clamps() {
        assert_eq!(unorm([2.0, -1.0, 0.5], 1.0), [255, 0, 128, 255]);
    }
}
