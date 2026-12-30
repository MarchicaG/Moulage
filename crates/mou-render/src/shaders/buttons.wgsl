// Pass of the buttoned centres (M8): the buttons, the buttonholes and the edge of the lap above.
// Appended to cloth.wgsl, cloth_smooth.wgsl and band.wgsl, whose cloth, patches, stitches and
// button it draws: one module, `buttons.rs`. The buffers are those of cloth_smooth.wgsl.
//
// Everything lies on triangles of the garment, read where the solver has them: the CPU says which
// ones, never where they are. A ribbon lies on them as they are drawn, curved (D204).

// How far the lap above stands off the half below, mm: `LAP_LIFT_MM` of `scene::worn_buttons`.
const LAP_LIFT: f32 = 0.8;

struct RibbonOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) rest_uv: vec2<f32>,
    @location(3) @interpolate(flat) piece: u32,
    @location(4) on: vec2<f32>,
    @location(5) @interpolate(flat) half: f32,
    @location(6) close: vec4<f32>,
    @location(7) along: vec4<f32>,
}

// `RibbonVertex` in buttons.rs: `at` the triangle and the piece, `share` of its corners and the
// lift, `place` the point of the flat piece and that on the ribbon.
@vertex
fn vs_ribbon(
    @location(0) at: vec4<u32>,
    @location(1) share: vec4<f32>,
    @location(2) place: vec4<f32>,
    @location(3) half: f32,
) -> RibbonOutput {
    var out: RibbonOutput;
    let on_cloth = smooth_on(at.xyz, share.xyz);
    let n = unit_or(on_cloth.normal, vec3<f32>(0.0, 0.0, 1.0));
    out.world_pos = on_cloth.at + n * share.w;
    out.world_normal = n;
    out.clip = globals.view_proj * vec4<f32>(out.world_pos, 1.0);
    out.rest_uv = place.xy;
    out.piece = at.w;
    out.on = place.zw;
    out.half = half;
    // As the triangle below has them: a seam goes on across the lap.
    out.close = smooth_trim[at.x].close * share.x + smooth_trim[at.y].close * share.y
        + smooth_trim[at.z].close * share.z;
    out.along = smooth_trim[at.x].along * share.x + smooth_trim[at.y].along * share.y
        + smooth_trim[at.z].along * share.z;
    return out;
}

@fragment
fn fs_ribbon(in: RibbonOutput) -> @location(0) vec4<f32> {
    let px = length(fwidth(in.on));
    let across = fwidth(in.on);
    let edge = in.half == 0.0;
    var cloth_in: VertexOutput;
    cloth_in.clip = in.clip;
    cloth_in.world_pos = in.world_pos;
    cloth_in.world_normal = in.world_normal;
    cloth_in.rest_uv = in.rest_uv;
    cloth_in.piece = in.piece;
    // The edge of a lap is a finished edge like any other: where two are near, the nearer.
    let own = edge && TRIM_REACH - in.on.x > in.close.w;
    cloth_in.close = vec4<f32>(in.close.xyz, select(in.close.w, TRIM_REACH - in.on.x, own));
    cloth_in.along = vec4<f32>(in.along.xyz, select(in.along.w, in.on.y, own));
    let lit = shade(cloth_in, true, no_zip());
    if edge {
        return lit;
    }
    let thread = cloth.thread.rgb * dot(lit.rgb, vec3<f32>(0.33))
        / max(dot(cloth.face.rgb, vec3<f32>(0.33)), 1e-3);
    if in.half < 0.0 {
        // The topstitching of a fly: a row like those of the hems.
        let row = stitches(in.on.x, 0.0, in.on.y, across.x, across.y);
        return vec4<f32>(mix(lit.rgb * row.light, thread, cloth.thread.a * row.thread), 1.0);
    }
    // The buttonhole: a slit with its stitches around, as that of a waistband.
    let off = length(vec2<f32>(max(abs(in.on.x) - in.half, 0.0), in.on.y));
    let there = relief(4.0, px);
    let sewn = there * (1.0 - smoothstep(1.3 - 0.5 * px, 1.3 + 0.5 * px, off));
    let slit = there * bump(off, 0.35, px);
    let rgb = mix(lit.rgb, thread, 0.8 * cloth.thread.a * sewn) * (1.0 - 0.7 * slit);
    return vec4<f32>(rgb, 1.0);
}

// A button on the centre: the disc of `band.rs`, one instance of `ClothButton` each.
// It stands on the seam of the centre, whose two sides are drawn as straight as the solver has them.
@vertex
fn vs_worn_button(
    @location(0) at: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) between: vec4<u32>,
    @location(3) share: vec4<f32>,
    @location(4) size: f32,
) -> ButtonOutput {
    var out: ButtonOutput;
    let a = positions[between.x].xyz;
    let b = positions[between.y].xyz;
    let c = positions[between.z].xyz;
    let d = positions[between.w].xyz;
    let n = unit_or(smooth_normal[between.x].xyz * share.x + smooth_normal[between.y].xyz * share.y
        + smooth_normal[between.z].xyz * share.z + smooth_normal[between.w].xyz * share.w,
        vec3<f32>(0.0, 0.0, 1.0));
    let climb = a - b + c - d;
    let up = unit_or(climb - n * dot(climb, n), vec3<f32>(0.0, 1.0, 0.0));
    let right = cross(up, n);
    let origin = a * share.x + b * share.y + c * share.z + d * share.w + n * LAP_LIFT;
    let world = origin + 0.5 * size * (right * at.x + up * at.y) + n * (at.z * 0.16 * size);
    out.world_pos = world;
    out.world_normal = right * normal.x + up * normal.y + n * normal.z;
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    let m = globals.view_proj;
    let px = 2.0 * out.clip.w / (globals.viewport_px.y * length(vec3<f32>(m[0].y, m[1].y, m[2].y)));
    out.on = vec3<f32>(at.xy, 1.0 - smoothstep(0.25, 0.6, px / size));
    return out;
}
