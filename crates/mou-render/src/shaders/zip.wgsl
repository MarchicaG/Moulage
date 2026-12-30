// Zip pass (M8-T12): the solid parts of the zips of the garment, the slider with its pull and the
// stop, a few millimetres each. Layouts in `zip.rs`.
//
// One instance per part. A part is between two pairs of vertices of the garment, one on each side
// of the zip: their positions and normals are read here, from the buffers of the solver, so the
// part follows the cloth without the CPU ever knowing where it is.
//
// Axes of a part: x across the zip, y along it from the end of the slider, z out of the cloth.
// From afar it takes the colour of the cloth, so a handful of pixels does not flicker.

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

// 256 bytes, `ClothUniform` in cloth.rs; the same in cloth.wgsl (checked by tests/shaders.rs).
struct Cloth {
    // Linear RGB of the face side; alpha ignored.
    face: vec4<f32>,
    // Linear RGB of the back side; alpha ignored.
    back: vec4<f32>,
    // x: sheen, y: sheen roughness, z: gloss, w: gloss roughness (roughnesses clamped to
    // [0.05, 1] by `cloth.rs`).
    params: vec4<f32>,
    // The pieces shown apart (M4-b M4): x the selected one, y the one under the pointer;
    // 0xffffffff for none; z the weave (`Weave` in cloth.rs). Their vertices take the colour (rgb) of `selected` / `hovered`
    // by its weight (a), on both sides.
    pieces: vec4<u32>,
    selected: vec4<f32>,
    hovered: vec4<f32>,
    // The other yarn (rgb) and its share (a).
    yarn: vec4<f32>,
    // x: repeat in mm, y: relief, z: mottle, w: wear.
    weave: vec4<f32>,
    // x: anisotropy of the gloss, y: fuzz, z: width of the thread in mm, w: pucker.
    finish: vec4<f32>,
    // Seams. x: half width of the groove in mm, y: depth, z: shade, w: distance of the row of
    // stitches in mm, 0 for none.
    seam: vec4<f32>,
    // Finished edges. x: depth of a hem in mm, y: of another edge, z: fold, w: length of a
    // stitch in mm.
    hem: vec4<f32>,
    // The thread (rgb) and how much it shows (a).
    thread: vec4<f32>,
    // Zips. x: half of what is seen of the teeth in mm, y: from a tooth to the next in mm, z: 1
    // for metal, 0 for a coil, w: distance of the rows of stitches in mm, 0 for none.
    zip: vec4<f32>,
    // The teeth (rgb), the size of the slider (a); the tape behind them, how thick a waistband
    // is in mm (a); the slider, how wide the button of a waistband is in mm (a).
    zip_teeth: vec4<f32>,
    zip_tape: vec4<f32>,
    zip_slider: vec4<f32>,
}

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var<uniform> cloth: Cloth;
@group(2) @binding(0) var<storage, read> positions: array<vec4<f32>>;
@group(2) @binding(1) var<storage, read> normals: array<vec4<f32>>;

const SKY_LIGHT: vec3<f32> = vec3<f32>(0.44, 0.45, 0.47);
const GROUND_LIGHT: vec3<f32> = vec3<f32>(0.21, 0.20, 0.19);
const SUN_LIGHT: vec3<f32> = vec3<f32>(0.53, 0.53, 0.53);
const PI: f32 = 3.14159265;
// The solids of `zip.rs`.
const PULL: f32 = 1.0;
const STOP: f32 = 2.0;
// `ZipPart::kind` of a stop.
const STOP_PART: u32 = 1u;
// The stop is made for teeth 2.2 mm wide on each side of the middle.
const STOP_HALF_MM: f32 = 2.2;

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    // How much of the part is left to see at this distance.
    @location(2) @interpolate(flat) shown: f32,
}

// Between the two sides, at `at` and `share`: the place, or the direction of the cloth outwards.
fn place(at: vec4<u32>, share: vec2<f32>) -> vec3<f32> {
    let a = mix(positions[at.x].xyz, positions[at.y].xyz, share.x);
    let b = mix(positions[at.z].xyz, positions[at.w].xyz, share.y);
    return 0.5 * (a + b);
}

fn unit(v: vec3<f32>, otherwise: vec3<f32>) -> vec3<f32> {
    let len2 = dot(v, v);
    return select(otherwise, v * inverseSqrt(max(len2, 1e-12)), len2 > 1e-10);
}

@vertex
fn vs_main(
    @location(0) solid: vec4<f32>,
    @location(1) solid_normal: vec4<f32>,
    @location(2) at: vec4<u32>,
    @location(3) towards: vec4<u32>,
    @location(4) share: vec4<f32>,
    @location(5) kind: u32,
) -> VertexOutput {
    var out: VertexOutput;
    if (solid.w == STOP) != (kind == STOP_PART) {
        // Of the other kind of part: no triangle.
        out.clip = vec4<f32>(0.0, 0.0, 0.0, 1.0);
        out.shown = 0.0;
        return out;
    }
    var o = place(at, share.xy);
    let n = unit(normals[at.x].xyz + normals[at.y].xyz + normals[at.z].xyz + normals[at.w].xyz,
        vec3<f32>(0.0, 0.0, 1.0));
    let run = positions[at.y].xyz - positions[at.x].xyz + positions[at.w].xyz
        - positions[at.z].xyz;
    var y = unit(run - n * dot(run, n), vec3<f32>(0.0, -1.0, 0.0));
    var z = n;
    var size = cloth.zip_teeth.a;
    if solid.w == STOP {
        // None on a zip that does not show.
        size = cloth.zip.x / STOP_HALF_MM;
    }
    if solid.w == PULL {
        // It hangs from the bridge: along the zip where that goes down, else straight down.
        let to = place(towards, share.zw) + n * 1.5;
        o += size * (2.6 * n - 1.0 * y);
        let along = unit(to - o, y);
        let fall = vec3<f32>(0.0, -1.0, 0.0);
        let hang = unit(fall - n * dot(fall, n) + 0.05 * y - 0.06 * n, y);
        y = unit(mix(hang, along, smoothstep(-0.1, 0.5, -y.y)), y);
        z = unit(n - y * dot(n, y), n);
    }
    let x = cross(y, z);
    let world = o + size * (x * solid.x + y * solid.y + z * solid.z);
    out.world_pos = world;
    out.world_normal = x * solid_normal.x + y * solid_normal.y + z * solid_normal.z;
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    // Millimetres in a pixel there.
    let m = globals.view_proj;
    let px = 2.0 * out.clip.w / (globals.viewport_px.y * length(vec3<f32>(m[0].y, m[1].y, m[2].y)));
    out.shown = 1.0 - smoothstep(1.2, 3.5, px / size * select(1.0, 1.6, solid.w == STOP));
    return out;
}

// GGX distribution, alpha = roughness².
fn d_ggx(alpha: f32, n_dot_h: f32) -> f32 {
    let a2 = alpha * alpha;
    let f = (n_dot_h * a2 - n_dot_h) * n_dot_h + 1.0;
    return a2 / (PI * f * f);
}

// Height-correlated Smith visibility for GGX.
fn v_smith(alpha: f32, n_dot_v: f32, n_dot_l: f32) -> f32 {
    let a2 = alpha * alpha;
    let gv = n_dot_l * sqrt(n_dot_v * n_dot_v * (1.0 - a2) + a2);
    let gl = n_dot_v * sqrt(n_dot_l * n_dot_l * (1.0 - a2) + a2);
    return 0.5 / max(gv + gl, 1e-5);
}

// The light a polished metal of `color` sends to the eye `v`; the same in cloth.wgsl.
fn metal(n: vec3<f32>, v: vec3<f32>, color: vec3<f32>) -> vec3<f32> {
    let l = globals.light_dir;
    let n_dot_l = max(dot(n, l), 0.0);
    let n_dot_v = clamp(dot(n, v), 1e-2, 1.0);
    let h = normalize(l + v);
    let up = 2.0 * dot(n, v) * n.y - v.y;
    let around = mix(GROUND_LIGHT * 0.4, SKY_LIGHT * 1.9, smoothstep(-0.4, 0.9, up));
    let spot = PI * n_dot_l * d_ggx(0.13, max(dot(n, h), 0.0)) * v_smith(0.13, n_dot_v, n_dot_l);
    return color * (0.6 * around + SUN_LIGHT * (0.3 * n_dot_l + min(0.5 * spot, 2.0)));
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let to_eye = globals.eye - in.world_pos;
    let v = to_eye * inverseSqrt(max(dot(to_eye, to_eye), 1e-12));
    let n = unit(in.world_normal, v);
    let part = metal(n, v, cloth.zip_slider.rgb);
    let light = mix(GROUND_LIGHT, SKY_LIGHT, 0.5 * n.y + 0.5)
        + SUN_LIGHT * max(dot(n, globals.light_dir), 0.0);
    return vec4<f32>(mix(cloth.face.rgb * light, part, in.shown), 1.0);
}
