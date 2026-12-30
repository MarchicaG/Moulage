// Line pass: thick anti-aliased segments with round caps, interface of D25.
//
// One instance = one segment a–b in world space (mm), drawn as a screen-space quad of
// 6 vertices (no vertex buffer besides the instance buffer, no index buffer):
//   draw(0..6, 0..instance_count)
// A segment of zero length is a disc (a node). Output is premultiplied alpha.
//
// The reflected half (M3-T12) is the same draw with globals whose view_proj and eye are
// mirrored: the bias still moves towards the (mirrored) eye, and the quad is built on
// screen from the projected ends, symmetric about the segment, so the reflection does not
// change on which side the width lies.
//
// Instance layout, 32 bytes:
//   @location(0) a: vec3f         offset 0
//   @location(1) width_px: f32    offset 12   CSS px, full width
//   @location(2) b: vec3f         offset 16
//   @location(3) color: vec4f     offset 28   Unorm8x4, linear RGB, straight alpha

// Must stay identical in body.wgsl and lines.wgsl (checked by tests/shaders.rs).
/// Linear colour the reflected lines tend to, and how strongly (times `mirror_tint`).
const MIRROR_LINE_MID: vec3<f32> = vec3<f32>(0.10, 0.17, 0.28);
const MIRROR_LINE_GAIN: f32 = 1.5;

struct Globals {
    view_proj: mat4x4<f32>,
    view: mat4x4<f32>,
    eye: vec3<f32>,
    // 0 for the drawn half; above 0 for the reflected half (M3-T12): its colour moves this
    // far towards white. Fills the padding after `eye`: the layout stays 192 bytes.
    mirror_tint: f32,
    viewport_px: vec2<f32>,
    px_scale: f32,
    line_bias_mm: f32,
    light_dir: vec3<f32>,
    // The body is drawn this far further from the eye along each eye ray, mm: above 0
    // only while a garment is drawn (M4-T25). Fills the padding after `light_dir`.
    body_depth_mm: f32,
    body_color: vec4<f32>,
}

@group(0) @binding(0) var<uniform> globals: Globals;

// The quad extends this many physical pixels beyond the capsule on every side, so the
// whole 1 px coverage ramp, and every MSAA sample of a pixel it touches, is inside it.
const FEATHER_PX: f32 = 1.0;
// Lines thinner than this are drawn this wide and faded in proportion: same integrated
// coverage, no crawling when a hairline moves across the pixel grid.
const MIN_WIDTH_PX: f32 = 1.0;
// Segments are clipped to clip-space w >= NEAR_CLIP_W before the perspective divide.
// With a perspective projection w is the distance in mm along the view axis, so this
// must stay below the camera's near plane; the rasteriser then clips at the real one.
const NEAR_CLIP_W: f32 = 1.0;
// Extra bias in units of the line's half width on the surface: 1 keeps the whole width
// in front of surfaces tilted up to 45 degrees from the screen plane (see `biased`).
const SLOPE_BIAS: f32 = 1.0;
// The bias never moves a point more than this fraction of its distance to the eye.
const MAX_BIAS_FRACTION: f32 = 0.5;

struct Instance {
    @location(0) a: vec3<f32>,
    @location(1) width_px: f32,
    @location(2) b: vec3<f32>,
    @location(3) color: vec4<f32>,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    // Position in the segment frame, physical px: x along a→b from a, y across.
    // Screen-linear: the quad is built in screen space, and perspective-correct
    // interpolation would bend the frame when the two ends have different w.
    @location(0) @interpolate(linear) q: vec2<f32>,
    // x = segment length on screen (px), y = capsule radius (px), z = alpha scale.
    @location(1) @interpolate(flat) shape: vec3<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
}

// Moves p towards the eye along its own view ray, by line_bias_mm plus the on-surface
// size of the line's half width.
//
// D25 asks for the shift "in view space"; the view matrix is a rigid motion, so the same
// shift done in world space with `eye` is identical, and it needs no separate projection
// matrix. Moving along the view ray, not along the view axis, leaves the projected pixel
// where it was: only depth changes. Clip z is never touched, so this holds whatever the
// depth encoding or comparison (reversed or not).
//
// Why the second term. The quad faces the screen and has one depth across its width,
// while the surface under it is tilted: at `reach_px` pixels from the centre line a
// surface tilted by θ from the screen plane is reach_mm · tan θ nearer than the centre,
// and would cut the line (or a node disc) in half. Lifting by SLOPE_BIAS · reach_mm keeps
// the full width visible up to tan θ = SLOPE_BIAS; the price is that a line shows through
// anything less than that distance in front of it.
//
// reach_mm = reach_px · w / (p11 · half_viewport.y): one pixel is 1 / half_viewport.y in
// NDC, and NDC y = p11 · y_view / w. p11, the vertical scale of the projection, is the
// length of the xyz part of the second row of view_proj, because that row is p11 times a
// unit row of the view rotation. With an orthographic projection w = 1 and the same
// formula holds.
fn biased(p: vec3<f32>, reach_px: f32) -> vec3<f32> {
    let vp = globals.view_proj;
    let p11 = length(vec3<f32>(vp[0][1], vp[1][1], vp[2][1]));
    let w = dot(vec4<f32>(vp[0][3], vp[1][3], vp[2][3], vp[3][3]), vec4<f32>(p, 1.0));
    let mm_per_px = max(w, 0.0) / max(p11 * 0.5 * globals.viewport_px.y, 1e-6);

    let to_eye = globals.eye - p;
    let dist = length(to_eye);
    let wanted = globals.line_bias_mm + SLOPE_BIAS * reach_px * mm_per_px;
    let shift = min(wanted, MAX_BIAS_FRACTION * dist);
    return p + to_eye * (shift / max(dist, 1e-6));
}

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32, instance: Instance) -> VertexOutput {
    // Two triangles, counter-clockwise in NDC (y up): x = end (0 = a, 1 = b), y = side.
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    );
    let corner = corners[vertex_index % 6u];

    let width = instance.width_px * globals.px_scale;
    let drawn = max(width, MIN_WIDTH_PX);
    let radius = 0.5 * drawn;
    let reach = radius + FEATHER_PX;

    var clip_a = globals.view_proj * vec4<f32>(biased(instance.a, reach), 1.0);
    var clip_b = globals.view_proj * vec4<f32>(biased(instance.b, reach), 1.0);

    var out: VertexOutput;
    // The reflected half goes part of the way to a mid blue-grey (M3-T12): lighter than the
    // drawn line, but still dark against the light body (a tint towards white made a dark
    // line vanish). With mirror_tint = 0 the colour is unchanged to the bit.
    let rgb = instance.color.rgb;
    let k = globals.mirror_tint * MIRROR_LINE_GAIN;
    out.color = vec4<f32>(rgb + (MIRROR_LINE_MID - rgb) * k, instance.color.a);

    // Near clipping. A point with w <= 0 is behind the eye and its perspective divide
    // mirrors it through the centre, so the quad cannot be built from it. Clip space is
    // linear in world space: the point of the segment with w = NEAR_CLIP_W is a plain
    // interpolation of the two clip positions.
    if clip_a.w < NEAR_CLIP_W && clip_b.w < NEAR_CLIP_W {
        // Entirely behind: all six vertices coincide, the triangles have no area.
        out.clip = vec4<f32>(0.0, 0.0, 0.0, 1.0);
        out.q = vec2<f32>(0.0);
        out.shape = vec3<f32>(0.0);
        return out;
    }
    if clip_a.w < NEAR_CLIP_W {
        clip_a = mix(clip_a, clip_b, (NEAR_CLIP_W - clip_a.w) / (clip_b.w - clip_a.w));
    } else if clip_b.w < NEAR_CLIP_W {
        clip_b = mix(clip_b, clip_a, (NEAR_CLIP_W - clip_b.w) / (clip_a.w - clip_b.w));
    }

    // Ends in physical pixels, origin at the viewport centre, y up (NDC scaled by half
    // the viewport). Only differences are used, so neither the origin nor the y
    // direction of the framebuffer matters.
    let half_viewport = 0.5 * globals.viewport_px;
    let px_a = clip_a.xy / clip_a.w * half_viewport;
    let px_b = clip_b.xy / clip_b.w * half_viewport;

    // Frame of the segment on screen. Zero length (a node, or a segment seen end-on):
    // any direction will do, the capsule degenerates to a disc.
    let delta = px_b - px_a;
    let len = length(delta);
    var dir = vec2<f32>(1.0, 0.0);
    if len > 1e-4 {
        dir = delta / len;
    }
    let normal = vec2<f32>(-dir.y, dir.x);

    // Each corner sits `reach` beyond its end along the segment and `reach` to one side.
    let along = (2.0 * corner.x - 1.0) * reach;
    let across = corner.y * reach;
    let offset_px = dir * along + normal * across;

    // Back to clip space: a pixel offset is an NDC offset of offset_px / half_viewport,
    // multiplied by w to survive the divide. z and w stay those of the end, so depth
    // varies only along the segment and the caps take the depth of their end.
    var clip = clip_a;
    if corner.x > 0.5 {
        clip = clip_b;
    }
    out.clip = vec4<f32>(clip.xy + offset_px / half_viewport * clip.w, clip.zw);
    out.q = vec2<f32>(corner.x * len + along, across);
    out.shape = vec3<f32>(len, radius, clamp(width / drawn, 0.0, 1.0));
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // Signed distance to a capsule: distance to the nearest point of the segment
    // [0, len] on the x axis, minus the radius.
    let len = in.shape.x;
    let radius = in.shape.y;
    let nearest_x = clamp(in.q.x, 0.0, len);
    let dist = length(vec2<f32>(in.q.x - nearest_x, in.q.y)) - radius;

    // Coverage of a pixel by a straight edge at signed distance `dist` from its centre,
    // box filter approximated by a 1 px linear ramp: 1 inside, 0.5 on the edge, 0 outside.
    let coverage = clamp(0.5 - dist, 0.0, 1.0);

    let alpha = in.color.a * in.shape.z * coverage;
    return vec4<f32>(in.color.rgb * alpha, alpha);
}
