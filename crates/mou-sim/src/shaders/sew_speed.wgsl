// One speed for what is sewn together (T7 of M8), once per colour of the links. The reference
// is `mou_sim::cpu::weld_speeds`: the same operations in the same order.
//
// The two ends of a closed seam are one point of the garment, and a point has one speed: that
// of their masses together, `v = (ma·va + mb·vb) / (ma + mb)`, with `m = 1/w`. It is the
// impact of two bodies that stay together: the momentum is kept, the energy never grows.
//
// One invocation per link of the colour; the links of a colour share no vertex. Three storage
// buffers (`PASSES`, "weld_speeds").

struct Uniforms {
    gravity_dt: vec3<f32>,
    dt: f32,
    alpha_weft: f32,
    alpha_warp: f32,
    alpha_bias: f32,
    alpha_bend: f32,
    alpha_link: f32,
    growth: f32,
    ramp: f32,
    friction: f32,
    thickness: f32,
    inv_dt: f32,
    keep: f32,
    compression: f32,
}

// The colour of this dispatch: `links[first .. first + count]`.
struct Range {
    first: u32,
    count: u32,
}

// `mou_sim::cpu::Link`, 16 bytes.
struct Link {
    a: u32,
    b: u32,
    rest0: f32,
    rest1: f32,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var<uniform> range: Range;
@group(0) @binding(2) var<storage, read> pos: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> vel: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> links: array<Link>;

// `cpu::DENOMINATOR_FLOOR`.
const DENOMINATOR_FLOOR: f32 = 1e-20;

@compute @workgroup_size(64)
fn sew_speed_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= range.count || u.ramp < 1.0 {
        return;
    }
    let link = links[range.first + id.x];
    // A cord ends longer than 0: its ends are two points.
    if link.rest1 != 0.0 {
        return;
    }
    let wa = pos[link.a].w;
    let wb = pos[link.b].w;
    // `ma / (ma + mb) = wb / (wa + wb)`: a pinned end (`w = 0`) has all the mass.
    let d = (vel[link.b].xyz - vel[link.a].xyz) / max(wa + wb, DENOMINATOR_FLOOR);
    vel[link.a] = vec4<f32>(vel[link.a].xyz + d * wa, 0.0);
    vel[link.b] = vec4<f32>(vel[link.b].xyz - d * wb, 0.0);
}
