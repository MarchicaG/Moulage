// Body pass: opaque neutral surface, lit in linear space (D6), interface of D25.
//
// Vertex buffers: 0 = positions, 1 = normals, both world space in mm, 16-byte stride.
// The depth state belongs to the pipeline (reversed depth, D15): nothing here reads or
// writes clip z, so the shader holds for either depth direction.

// Must stay identical in body.wgsl, lines.wgsl, pieces.wgsl and cloth.wgsl
// (checked by tests/shaders.rs).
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

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
}

@vertex
fn vs_main(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>) -> VertexOutput {
    var out: VertexOutput;
    // Pushed back along its own eye ray: the same pixels, a farther depth, so a garment
    // resting just off the skin wins the depth test where it dips between its vertices
    // (M4-T25). Zero without a garment.
    let ray = position - globals.eye;
    let back = ray * (globals.body_depth_mm * inverseSqrt(max(dot(ray, ray), 1e-12)));
    out.clip = globals.view_proj * vec4<f32>(position + back, 1.0);
    out.world_pos = position;
    out.world_normal = normal;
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

    let rgb = globals.body_color.rgb * (ambient + sun + vec3<f32>(rim));
    // Premultiplied alpha, like the line pass; with an opaque body colour it is a no-op.
    let a = globals.body_color.a;
    return vec4<f32>(rgb * a, a);
}

// The ease shell (M4-T33): the working surface drawn around the opaque body while the ease is
// above 0, as air between the body and the garment, not as a second body. A light neutral
// tint, almost clear where the surface faces the eye and denser towards its silhouette, where
// the eye crosses more of it: the outline of the volume reads, the body inside stays seen.
const SHELL_COLOR: vec3<f32> = vec3<f32>(0.42, 0.50, 0.62);
const SHELL_ALPHA_FACING: f32 = 0.10;
const SHELL_ALPHA_EDGE: f32 = 0.45;
const SHELL_EDGE_POWER: f32 = 2.0;

@fragment
fn fs_shell(in: VertexOutput) -> @location(0) vec4<f32> {
    let len2 = dot(in.world_normal, in.world_normal);
    var n = vec3<f32>(0.0, 1.0, 0.0);
    if len2 > 1e-12 {
        n = in.world_normal * inverseSqrt(len2);
    }
    let to_eye = globals.eye - in.world_pos;
    let v = to_eye * inverseSqrt(max(dot(to_eye, to_eye), 1e-12));
    let edge = pow(1.0 - clamp(dot(n, v), 0.0, 1.0), SHELL_EDGE_POWER);
    let a = mix(SHELL_ALPHA_FACING, SHELL_ALPHA_EDGE, edge);
    let ambient = mix(GROUND_LIGHT, SKY_LIGHT, 0.5 * n.y + 0.5);
    let sun = SUN_LIGHT * max(dot(n, globals.light_dir), 0.0);
    let rgb = SHELL_COLOR * (ambient + sun);
    return vec4<f32>(rgb * a, a);
}
