// Pass 2 of a substep, once per colour (M4-T13, D64): the stretch of the triangles of one
// colour. The reference is `mou_sim::cpu::strain_colored` with `solve_triangle`: the same
// operations in the same order.
//
// One invocation per triangle of the colour. The triangles of a colour share no vertex, so
// every invocation reads and writes positions nobody else touches in this dispatch: a
// parallel Gauss–Seidel sweep, and the same bytes at every run. The colour is a range of
// `tri_order`, given by a small uniform at a dynamic offset (one bind group for all the
// colours). Five storage buffers (`PASSES`, "strain").
//
// The three constraints of a triangle, solved one after the other on its own corners:
// shear, weft, warp. With `e1`, `e2` its edges from vertex 0 and `inv` = [a, b, c, d] the
// inverse of the matrix of the rest edges, the columns of the deformation gradient are
// `F_u = a·e1 + c·e2` (weft) and `F_v = b·e1 + d·e2` (warp) (Müller et al. 2014, "Strain
// based dynamics", here on the columns: the threads do not see each other):
//   shear `C = F_u·F_v − g_uv`, weft `C = |F_u| − √g_uu`, warp `C = |F_v| − √g_vv`,
// each one XPBD iteration from a zero multiplier (Macklin et al. 2019, "Small steps in
// physics simulation"): `Δλ = −C / (Σ wᵢ|∇ᵢC|² + α̃)`, `Δxᵢ = wᵢ ∇ᵢC Δλ`.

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

// The colour of this dispatch: `tri_order[first .. first + count]`.
struct Range {
    first: u32,
    count: u32,
}

// `mou_sim::cpu::TriRest`, 32 bytes.
struct TriRest {
    // [a, b, c, d]: the inverse of the matrix of the two rest edges.
    inv: vec4<f32>,
    // (g_uu, g_uv, g_vv) the triangle starts from (D61); (1, 0, 1) is the paper.
    metric0: vec3<f32>,
    // One over the rest area, 1/mm²; 0 for an inert triangle.
    inv_area: f32,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var<uniform> range: Range;
@group(0) @binding(2) var<storage, read_write> pos: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> disp: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> indices: array<u32>;
@group(0) @binding(5) var<storage, read> tri_rest: array<TriRest>;
@group(0) @binding(6) var<storage, read> tri_order: array<u32>;

// `cpu::STRETCH_FLOOR`: a column of F shorter than this has no direction.
const STRETCH_FLOOR: f32 = 1e-9;
// `cpu::DENOMINATOR_FLOOR`.
const DENOMINATOR_FLOOR: f32 = 1e-20;
// `cpu::BUCKLE_MM2`.
const BUCKLE_MM2: f32 = 142.482;
// `f32::MAX`, written exactly: a compliance saturates there instead of becoming infinite.
const F32_MAX: f32 = 0x1.fffffep+127f;

// One thread: the column `f` of F against the length `sqrt(goal)`. `p`, `q` are the
// gradients of the column with respect to vertices 1 and 2 (times the identity), `−(p + q)`
// that of vertex 0. Returns the direction of the thread (xyz) and the multiplier (w).
//
// A thread pushed shorter than its rest gives way more easily (D79): its compliance is
// divided by `compression`; at 1 it is as stiff pushed as pulled. But never more easily than
// the cloth buckles: its compliance is at most the one that makes it push back with the load
// of Euler for the shortest wave of the lattice (`cpu::BUCKLE_MM2`).
fn thread(f: vec3<f32>, p: f32, q: f32, goal: f32, alpha: f32, w: vec3<f32>, inv_area: f32) -> vec4<f32> {
    let len = length(f);
    let dir = f / max(len, STRETCH_FLOOR);
    let constraint = len - sqrt(goal);
    let give = abs(u.compression);
    let soft = give < 1.0 && constraint < 0.0;
    // `cpu::crushed`: never softer than the load that buckles the cloth lets it be; a negative
    // `compression` asks for the soft thread alone.
    let folded = max(alpha, -constraint * u.alpha_bend * BUCKLE_MM2);
    let held = select(F32_MAX, folded, u.compression > 0.0);
    let compliance = select(alpha, min(min(alpha / give, F32_MAX), held), soft);
    let r = -(p + q);
    let denominator = w.x * (r * r) + w.y * (p * p) + w.z * (q * q) + inv_area * compliance;
    let lambda = -constraint / max(denominator, DENOMINATOR_FLOOR);
    return vec4<f32>(dir, lambda);
}

// `gpu::solver::WORKGROUP_SIZE`.
@compute @workgroup_size(64)
fn strain_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= range.count {
        return;
    }
    let t = tri_order[range.first + id.x];
    let i0 = indices[3u * t];
    let i1 = indices[3u * t + 1u];
    let i2 = indices[3u * t + 2u];
    let x0 = pos[i0];
    let x1 = pos[i1];
    let x2 = pos[i2];
    // Differences of positions only (D65).
    let e1 = x1.xyz - x0.xyz;
    let e2 = x2.xyz - x0.xyz;
    let w = vec3<f32>(x0.w, x1.w, x2.w);
    let rest = tri_rest[t];
    let a = rest.inv.x;
    let b = rest.inv.y;
    let c = rest.inv.z;
    let d = rest.inv.w;
    // The rest metric now: `m + s·(target − m)`, not `mix()`, so that a start metric equal
    // to the paper gives the paper exactly whatever the growth.
    let g_uu = rest.metric0.x + u.growth * (1.0 - rest.metric0.x);
    let g_uv = rest.metric0.y + u.growth * (0.0 - rest.metric0.y);
    let g_vv = rest.metric0.z + u.growth * (1.0 - rest.metric0.z);

    // Shear.
    let fu = e1 * a + e2 * c;
    let fv = e1 * b + e2 * d;
    let shear = dot(fu, fv) - g_uv;
    let grad1 = fv * a + fu * b;
    let grad2 = fv * c + fu * d;
    let grad0 = -(grad1 + grad2);
    let denominator = w.x * dot(grad0, grad0) + w.y * dot(grad1, grad1) + w.z * dot(grad2, grad2)
        + rest.inv_area * u.alpha_bias;
    let lambda = -shear / max(denominator, DENOMINATOR_FLOOR);
    var d0 = grad0 * (w.x * lambda);
    var d1 = grad1 * (w.y * lambda);
    var d2 = grad2 * (w.z * lambda);

    // Weft, on the edges as the shear left them.
    let weft = thread((e1 + (d1 - d0)) * a + (e2 + (d2 - d0)) * c, a, c, g_uu, u.alpha_weft, w, rest.inv_area);
    d0 += weft.xyz * (w.x * -(a + c) * weft.w);
    d1 += weft.xyz * (w.y * a * weft.w);
    d2 += weft.xyz * (w.z * c * weft.w);

    // Warp, last: the last one solved is the best kept, and the warp carries the weight.
    let warp = thread((e1 + (d1 - d0)) * b + (e2 + (d2 - d0)) * d, b, d, g_vv, u.alpha_warp, w, rest.inv_area);
    d0 += warp.xyz * (w.x * -(b + d) * warp.w);
    d1 += warp.xyz * (w.y * b * warp.w);
    d2 += warp.xyz * (w.z * d * warp.w);

    pos[i0] = vec4<f32>(x0.xyz + d0, x0.w);
    pos[i1] = vec4<f32>(x1.xyz + d1, x1.w);
    pos[i2] = vec4<f32>(x2.xyz + d2, x2.w);
    disp[i0] = vec4<f32>(disp[i0].xyz + d0, 0.0);
    disp[i1] = vec4<f32>(disp[i1].xyz + d1, 0.0);
    disp[i2] = vec4<f32>(disp[i2].xyz + d2, 0.0);
}
