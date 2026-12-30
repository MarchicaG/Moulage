// Pass 3 of a substep (M4-T13, D64): bending, one gather per vertex over its hinges into
// `delta`; `apply.wgsl` then moves the vertices. The reference is `mou_sim::cpu::bend`:
// the same sum in the same order.
//
// Bergou et al. 2006 ("A quadratic bending model for inextensible surfaces"): for a hinge
// flat at rest the energy is `½·k_bend·|q|²`, `q = Σ kᵢxᵢ` with the cotangent weights of
// `Hinge::k`. As an XPBD constraint `C = |q|` with compliance `1/k_bend`:
// `Δxᵢ = −wᵢ kᵢ q / (Σ wⱼkⱼ² + α̃)`: no angle, no normal, no square root. `q` is taken on
// the edges from vertex 0 (the weights sum to zero), never on the positions (D65).
//
// A Jacobi pass, so with mass splitting (Tonge et al. 2012, "Mass splitting for jitter-free
// parallel rigid body simulation"): a vertex in `n` hinges is `n` bodies of mass `m/n`,
// hence the valences in the denominator; the vertex moves by the sum of its shares.
//
// One invocation per vertex, which writes only its own `delta`: no colours. Five storage
// buffers (`PASSES`, "bend"); `pos` and `delta` are bound for exactly the vertices of the
// garment and the offsets for one more.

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

// `mou_sim::cpu::Hinge`, 32 bytes: the two vertices of the edge, then the opposite one of
// each triangle; their weights, 1/mm.
struct Hinge {
    v: vec4<u32>,
    k: vec4<f32>,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var<storage, read> pos: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> hinges: array<Hinge>;
// Row of vertex v: entries [offsets[v], offsets[v + 1]).
@group(0) @binding(3) var<storage, read> vert_hinge_offsets: array<u32>;
// A corner: 4 · hinge + which of its four vertices.
@group(0) @binding(4) var<storage, read> vert_hinge_entries: array<u32>;
@group(0) @binding(5) var<storage, read_write> delta: array<vec4<f32>>;

// `cpu::DENOMINATOR_FLOOR`.
const DENOMINATOR_FLOOR: f32 = 1e-20;

// In how many hinges vertex `i` is.
fn valence(i: u32) -> f32 {
    return f32(vert_hinge_offsets[i + 1u] - vert_hinge_offsets[i]);
}

// `gpu::solver::WORKGROUP_SIZE`.
@compute @workgroup_size(64)
fn bend_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let v = id.x;
    if v >= arrayLength(&delta) {
        return;
    }
    let begin = vert_hinge_offsets[v];
    let end = vert_hinge_offsets[v + 1u];
    let w_own = pos[v].w;
    var sum = vec3<f32>(0.0);
    for (var e = begin; e < end; e++) {
        let entry = vert_hinge_entries[e];
        let hinge = hinges[entry / 4u];
        let k = hinge.k;
        let x0 = pos[hinge.v.x];
        let x1 = pos[hinge.v.y];
        let x2 = pos[hinge.v.z];
        let x3 = pos[hinge.v.w];
        let q = (x1.xyz - x0.xyz) * k.y + (x2.xyz - x0.xyz) * k.z + (x3.xyz - x0.xyz) * k.w;
        let denominator = valence(hinge.v.x) * x0.w * (k.x * k.x)
            + valence(hinge.v.y) * x1.w * (k.y * k.y)
            + valence(hinge.v.z) * x2.w * (k.z * k.z)
            + valence(hinge.v.w) * x3.w * (k.w * k.w)
            + u.alpha_bend;
        let scale = -(w_own * k[entry % 4u]) / max(denominator, DENOMINATOR_FLOOR);
        sum += q * scale;
    }
    delta[v] = vec4<f32>(sum, 0.0);
}
