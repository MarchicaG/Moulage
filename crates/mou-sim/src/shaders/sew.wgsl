// Pass 4 of a substep, once per colour of the links (M4-T16; D63, D79, D93): the seam pairs
// and the pieces of cord. The reference is `mou_sim::cpu::links`: the same operations in
// the same order.
//
// One invocation per link of the colour. The links of a colour share no vertex
// (`Cloth::check`), so every invocation reads and writes positions nobody else touches in
// this dispatch: a parallel Gauss–Seidel sweep, and the same bytes at every run. The colour
// is a range of `links`, given by a small uniform at a dynamic offset (one bind group for
// all the colours). Three storage buffers (`PASSES`, "links").
//
// A distance constraint `C = |xa − xb| − r` whose rest length goes from `rest0` to `rest1`
// with the ramp of the step, `r = rest0 + ramp·(rest1 − rest0)`: a seam pair closes from
// where the pose left it to zero (D63), a piece of cord from its length in the pose to the
// paper over the ratio (D93). One XPBD iteration from a zero multiplier (Macklin et al.
// 2016, "XPBD"): `Δxa = −wa·(C / (wa + wb + α̃))·n`, `n = (xa − xb)/|xa − xb|`. Written as
// `(1 − r/|d|)·d` it needs no direction when `r = 0`, a closed seam: two vertices already
// together are left alone instead of being pushed along a direction of noise.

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
    // Rest distance when the ramp is 0, mm.
    rest0: f32,
    // Rest distance when the ramp is 1, mm: 0 for a seam pair.
    rest1: f32,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var<uniform> range: Range;
@group(0) @binding(2) var<storage, read_write> pos: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> disp: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> links: array<Link>;

// `cpu::LENGTH_FLOOR_MM`: two vertices nearer than this have no direction.
const LENGTH_FLOOR_MM: f32 = 1e-6;
// `cpu::DENOMINATOR_FLOOR`.
const DENOMINATOR_FLOOR: f32 = 1e-20;

@compute @workgroup_size(64)
fn sew_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= range.count {
        return;
    }
    let link = links[range.first + id.x];
    let xa = pos[link.a];
    let xb = pos[link.b];
    let d = xa.xyz - xb.xyz;
    let len = length(d);
    let rest = link.rest0 + u.ramp * (link.rest1 - link.rest0);
    let stretch = (len - rest) / max(len, LENGTH_FLOOR_MM);
    let correction = d * (stretch / max(xa.w + xb.w + u.alpha_link, DENOMINATOR_FLOOR));
    let da = correction * -xa.w;
    let db = correction * xb.w;
    pos[link.a] = vec4<f32>(xa.xyz + da, xa.w);
    pos[link.b] = vec4<f32>(xb.xyz + db, xb.w);
    disp[link.a] = vec4<f32>(disp[link.a].xyz + da, 0.0);
    disp[link.b] = vec4<f32>(disp[link.b].xyz + db, 0.0);
}
