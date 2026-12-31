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
//
// Then the folds, `mou_sim::cpu::fold`: past a right angle the torque of the quadratic model
// falls as the fold closes, and what force it has left lies in the two triangles and turns
// nothing, so a compressed fold snaps shut. Such a hinge gets, besides, the torque that makes
// its energy go as one over the distance between its two layers, as a loop of cloth does:
// `k_bend·c²·sin θ·(1 + cos θ)^(−3/2)` in all, faded in from 105° to 120°. It is applied
// along the gradient of the fold angle (Grinspun et al. 2003, "Discrete shells"), with one
// implicit step of the hinge alone. Up to 105° a hinge is left to the quadratic model.
//
// **The folds are a second loop over the hinges of the vertex, after the first, on purpose.**
// With the two in one loop the backend rounds the first term differently (it contracts other
// products and sums), and a garment that never folds past a right angle comes to rest
// elsewhere: measured on Metal, the hem of the wheel skirt in wool closes 0.12% more area with
// the fold term compiled in and never taken. Kept apart, the first loop gives the bytes it
// gave, and a vertex with no folded hinge keeps the `delta` the first loop wrote.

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
// `cpu::FOLD_OPEN_FLOOR`, `cpu::FOLD_AREAS_FLOOR_MM4`, the square of `cpu::LENGTH_FLOOR_MM`,
// `cpu::FOLD_FROM_COS`, `cpu::FOLD_WHOLE_COS` and `cpu::FOLD_GROWTH`.
const FOLD_OPEN_FLOOR: f32 = 1e-3;
const FOLD_AREAS_FLOOR_MM4: f32 = 1e-12;
const LENGTH_FLOOR_MM2: f32 = 1e-12;
const FOLD_FROM_COS: f32 = -0.25881905;
const FOLD_WHOLE_COS: f32 = -0.5;
const FOLD_GROWTH: f32 = 1.0;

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

    // The folds: `cpu::fold`, once the cloth is whole.
    if u.growth < FOLD_GROWTH {
        return;
    }
    var open = vec3<f32>(0.0);
    var folded = false;
    for (var e = begin; e < end; e++) {
        let entry = vert_hinge_entries[e];
        let hinge = hinges[entry / 4u];
        let x0 = pos[hinge.v.x];
        let x1 = pos[hinge.v.y];
        let x2 = pos[hinge.v.z];
        let x3 = pos[hinge.v.w];
        let edge = x1.xyz - x0.xyz;
        let to2 = x2.xyz - x0.xyz;
        let to3 = x3.xyz - x0.xyz;
        let n0 = cross(edge, to2);
        let n1 = cross(to3, edge);
        let across = dot(n0, n1);
        if across >= 0.0 {
            continue;
        }
        let l0 = dot(n0, n0);
        let l1 = dot(n1, n1);
        let e2 = dot(edge, edge);
        let areas = sqrt(l0 * l1);
        if areas <= FOLD_AREAS_FLOOR_MM4 || e2 <= LENGTH_FLOOR_MM2 {
            continue;
        }
        // Up to 105° the hinge is left to the first loop.
        let cos_fold = across / areas;
        if cos_fold >= FOLD_FROM_COS {
            continue;
        }
        // `cpu::fold_torque`: the loop's torque less the quadratic's and its slope, faded in
        // from 105° to 120°.
        let c = max(cos_fold, FOLD_OPEN_FLOOR - 1.0);
        let wide = 1.0 + c;
        let s = sqrt(max(1.0 - c * c, 0.0));
        let tight = 1.0 / (wide * sqrt(wide));
        let whole = s * (tight - 1.0);
        let span = FOLD_FROM_COS - FOLD_WHOLE_COS;
        let t = min((FOLD_FROM_COS - c) / span, 1.0);
        let fade = t * t * (3.0 - 2.0 * t);
        let torque = fade * whole;
        let slope = fade * (0.5 * (3.0 - c) * tight - c) + 6.0 * t * (1.0 - t) * s / span * whole;
        // The gradient of the angle: 0 for the side of a fold closed flat.
        let side = sign(dot(to3, n0));
        let len = sqrt(e2);
        let g2 = n0 * (side * len / l0);
        let g3 = n1 * (side * len / l1);
        let f0 = dot(to2, edge) / e2;
        let f1 = dot(to3, edge) / e2;
        let g0 = -(1.0 - f0) * g2 - (1.0 - f1) * g3;
        let g1 = -f0 * g2 - f1 * g3;
        let c2 = hinge.k.z * hinge.k.w * areas / e2;
        let spread = valence(hinge.v.x) * x0.w * dot(g0, g0)
            + valence(hinge.v.y) * x1.w * dot(g1, g1)
            + valence(hinge.v.z) * x2.w * dot(g2, g2)
            + valence(hinge.v.w) * x3.w * dot(g3, g3);
        let step = c2 * torque / max(c2 * slope * spread + u.alpha_bend, DENOMINATOR_FLOOR);
        var g = g0;
        switch entry % 4u {
            case 1u { g = g1; }
            case 2u { g = g2; }
            case 3u { g = g3; }
            default {}
        }
        open -= g * (w_own * step);
        folded = true;
    }
    if folded {
        delta[v] = vec4<f32>(sum + open, 0.0);
    }
}
