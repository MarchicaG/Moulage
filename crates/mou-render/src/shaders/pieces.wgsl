// Pieces pass (M2-T07): pattern pieces draped on the body, drawn after the body and before
// the lines, depth test without depth write, premultiplied alpha blending.
//
// Vertex buffers: 0 = positions (Float32x3, stride 16), 1 = normals (Float32x3, stride 16),
// 2 = colours (Unorm8x4, stride 4, straight alpha, sRGB-encoded values read as linear like
// the line colours). World space in mm. Lighting is the body's: same fixed light, same constants.
//
// The reflected half (M3-T12) is the same buffers drawn with globals mirrored about the
// body's mid-plane (view_proj and view times the reflection, eye and light_dir reflected):
// in those coordinates the bias, n·l and n·v are those of the reflected surface. Its
// pipeline has the opposite front face, so `front_facing` keeps its meaning.

// Must stay identical in body.wgsl, lines.wgsl and pieces.wgsl (checked by tests/shaders.rs).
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

// Hemisphere ambient: irradiance from a two-colour sky dome. The exact integral over the
// hemisphere around n is a blend with weight (1 + cos θ) / 2, θ = angle between n and
// "up" (+Y, D15). The slight cool/warm tint separates surfaces facing up from those
// facing down without colouring the body.
const SKY_LIGHT: vec3<f32> = vec3<f32>(0.44, 0.45, 0.47);
const GROUND_LIGHT: vec3<f32> = vec3<f32>(0.21, 0.20, 0.19);
// Directional light, Lambert. Sky + sun stay at or below 1 so the base colour never clips.
const SUN_LIGHT: vec3<f32> = vec3<f32>(0.53, 0.53, 0.53);
// Rim: (1 - n·v)^RIM_POWER, a Schlick-shaped falloff that brightens silhouettes only.
const RIM_STRENGTH: f32 = 0.12;
const RIM_POWER: f32 = 3.0;

// Pieces sit on the body surface: pull them towards the eye by half of line_bias_mm so they
// win the depth test against the body without covering the lines, which use the full bias.
// The shift runs along the view ray (only depth changes, the pixel does not move) and never
// touches clip z, so it holds for the reversed depth of D15.
const PIECE_BIAS_FRACTION: f32 = 0.5;
const MAX_BIAS_FRACTION: f32 = 0.5;

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) color: vec4<f32>,
}

@vertex
fn vs_main(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
) -> VertexOutput {
    let to_eye = globals.eye - position;
    let dist = length(to_eye);
    let shift = min(PIECE_BIAS_FRACTION * globals.line_bias_mm, MAX_BIAS_FRACTION * dist);
    let p = position + to_eye * (shift / max(dist, 1e-6));

    var out: VertexOutput;
    out.clip = globals.view_proj * vec4<f32>(p, 1.0);
    out.world_pos = position;
    out.world_normal = normal;
    out.color = color;
    return out;
}

@fragment
fn fs_main(in: VertexOutput, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    // Interpolated normals shorten: renormalise. A zero normal (degenerate triangle fan)
    // falls back to "up" instead of producing NaN.
    let len2 = dot(in.world_normal, in.world_normal);
    var n = vec3<f32>(0.0, 1.0, 0.0);
    if len2 > 1e-12 {
        n = in.world_normal * inverseSqrt(len2);
    }
    // Back faces (visible only if the pipeline does not cull) are lit from their own side.
    n = select(-n, n, front);

    let to_eye = globals.eye - in.world_pos;
    let v = to_eye * inverseSqrt(max(dot(to_eye, to_eye), 1e-12));

    let ambient = mix(GROUND_LIGHT, SKY_LIGHT, 0.5 * n.y + 0.5);
    let sun = SUN_LIGHT * max(dot(n, globals.light_dir), 0.0);
    let rim = RIM_STRENGTH * pow(1.0 - clamp(dot(n, v), 0.0, 1.0), RIM_POWER);

    let lit = in.color.rgb * (ambient + sun + vec3<f32>(rim));
    // The reflected half is lighter (M3-T12); with mirror_tint = 0 it is `lit` to the bit.
    let rgb = lit + (vec3<f32>(1.0) - lit) * globals.mirror_tint;
    // Premultiplied alpha, like the line pass.
    let a = in.color.a;
    return vec4<f32>(rgb * a, a);
}
