// Pass 5 of a substep (M4-T13; D76, D83, D85): the tapes along the closed loops of free
// border, one solve per loop. The reference is `mou_sim::cpu::bands`: the same operations
// in the same order, and its documentation says why each is there.
//
// One workgroup per loop. The loops share no vertex, so the workgroups write different
// elements of `pos`, `disp` and `delta`. One one-sided constraint for the whole loop,
// `C = Σ_k |x_{k+1} − x_k| − L ≤ 0`, `L = rest0 + ramp·(rest1 − rest0)`; its gradient at a
// vertex is the turning of the loop there, `t_{k−1} − t_k` (the gradient of the length of a
// polygon is its discrete curvature vector: one explicit step of curve shortening). One
// XPBD iteration from a zero multiplier, cut at `min_k s_k / (4·w_k)` (`s_k` the shorter
// side at the vertex): beyond it the step would turn a zigzag over (D85).
//
// First walk: the gradient (xyz) and the inverse mass (w) of every vertex, its side and its
// limit. Then the length, the denominator and the limit of the loop. Second walk, only if the
// loop is longer than its tape: the vertices move. Every gradient is so taken from the
// positions before the solve.
//
// The two walks are shared out among the invocations of the workgroup, every 64th vertex to
// each. An invocation keeps the gradients it finds; what it adds to the sums goes through `delta`,
// which nobody reads before writing it again. Not through workgroup memory: wgpu allocates
// for every pipeline that has some, each time it is set, and the frame loop allocates nothing of
// its own (`app_cloth_no_alloc`). The sums are one invocation's, in the order of the loop: a
// sum of `f32` depends on its order, and this is that of the reference. They are additions
// alone, of numbers at hand; it is the walks that wait for the memory of the device.
// A loop of more than `RING_MOST` vertices is walked by one invocation.
//
// The slot of place `k` is `delta[first + k]`, whichever way the loop is walked, and never that of the
// vertex there, which may be the place of another loop solved at the same time. The loops lie
// one after the other in `band_vertices` (`pack::tapes`), so no two have a slot in common; and
// no vertex is in them twice (`Cloth::check`), so there are no more places than vertices.
//
// Where the loop crosses a seam (`BAND_JUMP` on the vertex it is crossed from) the two
// vertices are one point of the garment: the step between them is in neither the sum nor
// `L` and its direction is never taken; both get the turning between the side that comes
// into the first and the side that leaves the second, and move with the inverse mass of
// the two together, counted once in the denominator.
//
// What the edge weighs (D83) is already in `pos.w`. Of the uniform block the pass reads
// `ramp` and `alpha_link`; it never looks at the skin. Five storage buffers (`PASSES`,
// "bands").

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

// The tapes of this dispatch: `bands[first .. first + count]`. The buffers may hold more
// (they grow by powers of two and keep what an earlier garment left).
struct Range {
    first: u32,
    count: u32,
}

// `mou_sim::cpu::Band`, 16 bytes: the loop is `band_vertices[first .. first + count]`.
struct Band {
    first: u32,
    count: u32,
    rest0: f32,
    rest1: f32,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var<uniform> range: Range;
@group(0) @binding(2) var<storage, read_write> pos: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> disp: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read_write> delta: array<vec4<f32>>;
@group(0) @binding(5) var<storage, read> bands: array<Band>;
@group(0) @binding(6) var<storage, read> band_vertices: array<u32>;

// `cpu::BAND_JUMP`.
const BAND_JUMP: u32 = 0x80000000u;
// `cpu::LENGTH_FLOOR_MM`: a side shorter than this has no direction.
const LENGTH_FLOOR_MM: f32 = 1e-6;
// `cpu::DENOMINATOR_FLOOR`.
const DENOMINATOR_FLOOR: f32 = 1e-20;
// `f32::MAX`, written exactly.
const F32_MAX: f32 = 0x1.fffffep+127f;

// The vertex at place `k` of the loop that starts at `first`, without its flag.
fn vertex_at(first: u32, k: u32) -> u32 {
    return band_vertices[first + k] & ~BAND_JUMP;
}

// Side `k` of a loop of `n` vertices, from its vertex `k` to the next: the unit vector
// along it (xyz) and its length (w).
fn side(first: u32, n: u32, k: u32) -> vec4<f32> {
    let d = pos[vertex_at(first, (k + 1u) % n)].xyz - pos[vertex_at(first, k)].xyz;
    let len = length(d);
    return vec4<f32>(d / max(len, LENGTH_FLOOR_MM), len);
}

// `gpu::solver::WORKGROUP_SIZE`.
const LANES: u32 = 64u;
// The vertices of a loop an invocation can have, and those of the longest loop they share: 3.8 m
// of border at the step of the product.
const LANE_MOST: u32 = 4u;
const RING_MOST: u32 = LANES * LANE_MOST;

// What the solve needs of the vertex at one place of the loop.
struct Turn {
    gradient: vec3<f32>,
    w: f32,
    // The side that leaves it, and the largest multiplier that does not turn it over.
    len: f32,
    stable: f32,
    jump_before: bool,
    jump_after: bool,
}

fn turn(first: u32, n: u32, k: u32) -> Turn {
    let previous = (k + n - 1u) % n;
    let next = (k + 1u) % n;
    let jump_before = (band_vertices[first + previous] & BAND_JUMP) != 0u;
    let jump_after = (band_vertices[first + k] & BAND_JUMP) != 0u;
    // The side that comes into the vertex and the one that leaves it, each taken beyond
    // the seam if the step next to the vertex is one.
    let before = select(previous, (previous + n - 1u) % n, jump_before);
    let after = select(k, next, jump_after);
    let side_in = side(first, n, before);
    let side_out = side(first, n, after);
    var w = pos[vertex_at(first, k)].w;
    if jump_before || jump_after {
        // Sewn to the vertex on the other side of the seam: the two as one body.
        let w_other = pos[vertex_at(first, select(previous, next, jump_after))].w;
        w = w * w_other / max(w + w_other, DENOMINATOR_FLOOR);
    }
    let stable = min(side_in.w, side_out.w) / max(4.0 * w, DENOMINATOR_FLOOR);
    return Turn(side_in.xyz - side_out.xyz, w, side_out.w, stable, jump_before, jump_after);
}

// The multiplier of a loop longer than its tape by `constraint`, 0 for one that is not.
fn multiplier(constraint: f32, denominator: f32, stable: f32) -> f32 {
    if constraint <= 0.0 {
        return 0.0;
    }
    return max(-constraint / max(denominator, DENOMINATOR_FLOOR), -stable);
}

// Moves vertex `v` by `lambda` along its gradient `g.xyz`, with the inverse mass `g.w`.
fn slide(v: u32, g: vec4<f32>, lambda: f32) {
    let correction = g.xyz * (g.w * lambda);
    let p = pos[v];
    pos[v] = vec4<f32>(p.xyz + correction, p.w);
    disp[v] = vec4<f32>(disp[v].xyz + correction, 0.0);
}

// The whole solve of a loop of any length, by one invocation.
fn walk(first: u32, n: u32, rest: f32) {
    var total = 0.0;
    var denominator = u.alpha_link;
    // The largest multiplier that turns no zigzag over.
    var stable = F32_MAX;
    for (var k = 0u; k < n; k++) {
        let at = turn(first, n, k);
        if !at.jump_after {
            total += at.len;
        }
        stable = min(stable, at.stable);
        if !at.jump_before {
            denominator += at.w * dot(at.gradient, at.gradient);
        }
        delta[first + k] = vec4<f32>(at.gradient, at.w);
    }
    let lambda = multiplier(total - rest, denominator, stable);
    if lambda == 0.0 {
        return;
    }
    for (var k = 0u; k < n; k++) {
        slide(vertex_at(first, k), delta[first + k], lambda);
    }
}

@compute @workgroup_size(64)
fn band_main(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_index) lane: u32) {
    if group.x >= range.count {
        return;
    }
    let band = bands[range.first + group.x];
    let first = band.first;
    let n = band.count;
    let rest = band.rest0 + u.ramp * (band.rest1 - band.rest0);
    if n > RING_MOST {
        if lane == 0u {
            walk(first, n, rest);
        }
        return;
    }
    var gradients: array<vec4<f32>, LANE_MOST>;
    for (var j = 0u; lane + j * LANES < n; j++) {
        let k = lane + j * LANES;
        let at = turn(first, n, k);
        gradients[j] = vec4<f32>(at.gradient, at.w);
        // The side is 0 where it is the step across a seam, the mass at the second vertex of one.
        delta[first + k] = vec4<f32>(
            select(at.len, 0.0, at.jump_after),
            select(at.w, 0.0, at.jump_before),
            dot(at.gradient, at.gradient),
            at.stable,
        );
    }
    storageBarrier();
    if lane == 0u {
        var total = 0.0;
        var denominator = u.alpha_link;
        var stable = F32_MAX;
        for (var k = 0u; k < n; k++) {
            let term = delta[first + k];
            total += term.x;
            denominator += term.y * term.z;
            stable = min(stable, term.w);
        }
        delta[first].x = multiplier(total - rest, denominator, stable);
    }
    storageBarrier();
    let lambda = delta[first].x;
    if lambda == 0.0 {
        return;
    }
    for (var j = 0u; lane + j * LANES < n; j++) {
        slide(vertex_at(first, lane + j * LANES), gradients[j], lambda);
    }
}
