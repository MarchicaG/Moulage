// The end of a substep with the contact of cloth on cloth, in one dispatch where there were five:
// `apply_touch_main`, `collide_main` twice (`cpu::SKIN_PASSES`), `settle_main` and
// `velocity_main`, one after the other for every vertex. Each of them reads and writes nothing
// but its own vertex and the field of the skin, so a vertex need not wait for the others between
// one and the next. Those files say what each does and why; here are the same operations in the
// same order, and the same bytes (`tests/gpu_touch.rs`).
//
// What it saves is the start and the end of four dispatches, most of what they cost on a garment
// of five thousand vertices: 9 µs a substep instead of 16 (Apple M6).
//
// One invocation per vertex. Five storage buffers (`TOUCH_PASSES`, "finish"), bound for exactly
// the vertices of the garment, one texture, no sampler. Two bind groups: what belongs to the
// solver, and the group of `apply_touch.wgsl`, of the contact.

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

// `gpu::solver::write_field`, 32 bytes.
struct Field {
    // Node (0, 0, 0), mm.
    origin: vec3<f32>,
    // Nodes per mm: one over `sdf::STEP_MM`.
    inv_step: f32,
    // Nodes of the grid along x, y and z: at least one each.
    dims: vec3<u32>,
    unused: u32,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var<uniform> field: Field;
@group(0) @binding(2) var<storage, read_write> vel: array<vec4<f32>>;
@group(0) @binding(3) var sdf: texture_3d<f32>;
@group(1) @binding(0) var<storage, read_write> pos: array<vec4<f32>>;
@group(1) @binding(1) var<storage, read_write> disp: array<vec4<f32>>;
@group(1) @binding(2) var<storage, read_write> delta: array<vec4<f32>>;
// Only loads and stores here: one invocation per vertex, and nobody else runs.
@group(1) @binding(3) var<storage, read_write> push: array<atomic<i32>>;

// `cpu::SKIN_PASSES`.
const SKIN_PASSES: u32 = 2u;
// `touch::PUSH_PER_MM`.
const PUSH_PER_MM: f32 = 65536.0;
// `touch::TOUCH_SPLIT_RELAX`.
const SPLIT_RELAX: f32 = 1.2;
// `touch::TOUCH_LOAD_KEEP`.
const LOAD_KEEP: f32 = 0.95;
// `touch::TOUCH_LOAD_KEPT_MOST`.
const LOAD_KEPT_MOST: f32 = 2.0;

// `cpu::LENGTH_FLOOR_MM`.
const LENGTH_FLOOR_MM: f32 = 1e-6;

// Under this the slope has no direction (mm per mm). The reference asks only that one over
// its length be finite; the two differ for lengths between 3e-39 and this, which a blend of
// half floats cannot give: the smallest slope that is not zero is about 1e-18.
const SLOPE_FLOOR: f32 = 1e-30;

// The two nodes round the grid coordinate `g` on an axis of `n` nodes, the weight of the
// second, and whether `g` is within the box on that axis: `cell` of `sdf.rs`.
struct Cell {
    low: u32,
    high: u32,
    t: f32,
    inside: bool,
}

fn cell(g: f32, n: u32) -> Cell {
    let top = f32(n - 1u);
    let inside = g >= 0.0 && g <= top;
    let c = clamp(g, 0.0, top);
    let low = min(u32(c), max(n, 2u) - 2u);
    let high = min(low + 1u, n - 1u);
    return Cell(low, high, c - f32(low), inside);
}

fn node(i: u32, j: u32, k: u32) -> f32 {
    return textureLoad(sdf, vec3<u32>(i, j, k), 0).x;
}

// `a + (b − a) · t`, as the reference writes it: not `mix`, which may be `a·(1 − t) + b·t`.
fn blend(a: f32, b: f32, t: f32) -> f32 {
    return a + (b - a) * t;
}

// `Collider::sample_steep` of the grid.
struct Skin {
    distance: f32,
    // The length of the slope, mm per mm; 0 where there is none, and `normal` is up.
    steep: f32,
    normal: vec3<f32>,
}

// `SdfGrid::sample_slope`: the trilinear blend of the eight nodes round `p`, along x on the
// four edges, then y, then z, and its derivative.
fn skin(p: vec3<f32>) -> Skin {
    let g = (p - field.origin) * field.inv_step;
    let cx = cell(g.x, field.dims.x);
    let cy = cell(g.y, field.dims.y);
    let cz = cell(g.z, field.dims.z);
    let v000 = node(cx.low, cy.low, cz.low);
    let v100 = node(cx.high, cy.low, cz.low);
    let v010 = node(cx.low, cy.high, cz.low);
    let v110 = node(cx.high, cy.high, cz.low);
    let v001 = node(cx.low, cy.low, cz.high);
    let v101 = node(cx.high, cy.low, cz.high);
    let v011 = node(cx.low, cy.high, cz.high);
    let v111 = node(cx.high, cy.high, cz.high);
    let x00 = blend(v000, v100, cx.t);
    let x10 = blend(v010, v110, cx.t);
    let x01 = blend(v001, v101, cx.t);
    let x11 = blend(v011, v111, cx.t);
    let y0 = blend(x00, x10, cy.t);
    let y1 = blend(x01, x11, cy.t);

    // The derivative of the blend on an axis: the differences along it, blended on the
    // other two; none along an axis `p` was moved on to enter the box.
    let dx = blend(blend(v100 - v000, v110 - v010, cy.t), blend(v101 - v001, v111 - v011, cy.t), cz.t);
    let dy = blend(x10 - x00, x11 - x01, cz.t);
    let dz = y1 - y0;
    let slope = vec3<f32>(
        select(0.0, dx, cx.inside),
        select(0.0, dy, cy.inside),
        select(0.0, dz, cz.inside),
    ) * field.inv_step;
    // Where there is no slope, up.
    let steep = sqrt(dot(slope, slope));
    if steep > SLOPE_FLOOR {
        return Skin(blend(y0, y1, cz.t), steep, slope * (1.0 / steep));
    }
    return Skin(blend(y0, y1, cz.t), 0.0, vec3<f32>(0.0, 1.0, 0.0));
}

// Two walls of a crease (`cpu::collide`, "Both walls at once"; D134): `cpu::WEDGE_COS`,
// `WEDGE_DET_MIN`, `WEDGE_STEEP_MIN`, `WEDGE_PUSH_MAX`.
const WEDGE_COS: f32 = 0.9;
const WEDGE_DET_MIN: f32 = 0.1;
const WEDGE_STEEP_MIN: f32 = 0.2;
const WEDGE_PUSH_MAX: f32 = 4.0;

struct Wedge {
    push: vec3<f32>,
    // The two pushes together, mm; 0 when there is no crease.
    load: f32,
    line: vec3<f32>,
}

// `cpu::wedge`.
fn wedge(p: vec3<f32>, wall: Skin, depth: f32) -> Wedge {
    let none = Wedge(vec3<f32>(0.0), 0.0, vec3<f32>(0.0));
    // Not while the garment is put on: nothing rests yet.
    if u.growth < 1.0 || wall.steep < WEDGE_STEEP_MIN {
        return none;
    }
    let first = depth / wall.steep;
    let other = skin(p + wall.normal * first);
    let c = dot(wall.normal, other.normal);
    let det = 1.0 - c * c;
    if other.distance >= u.thickness || other.steep < WEDGE_STEEP_MIN || c >= WEDGE_COS || det < WEDGE_DET_MIN {
        return none;
    }
    let second = c * first + (u.thickness - other.distance) / other.steep;
    let one = (first - c * second) / det;
    let two = (second - c * first) / det;
    let load = one + two;
    if one <= 0.0 || two <= 0.0 || load > WEDGE_PUSH_MAX * u.thickness {
        return none;
    }
    return Wedge(
        wall.normal * one + other.normal * two,
        load,
        cross(wall.normal, other.normal) * (1.0 / sqrt(det)),
    );
}

// What the skin does to a vertex at `p` that moved by `d` in this substep: how it is moved (xyz),
// and whether it is at all (w = 1).
fn pushed(p: vec3<f32>, d: vec3<f32>) -> vec4<f32> {
    let wall = skin(p);
    let depth = u.thickness - wall.distance;
    // Not `depth <= 0`: a vertex that is not a number is left alone, as the reference
    // leaves it (its field is "far" there).
    if !(depth > 0.0) {
        return vec4<f32>(0.0);
    }
    let both = wedge(p, wall, depth);
    if both.load > 0.0 {
        let along = both.line * dot(d + both.push, both.line);
        let taken = min(u.friction * both.load / max(sqrt(dot(along, along)), LENGTH_FLOOR_MM), 1.0);
        return vec4<f32>(both.push - along * taken, 1.0);
    }
    // The push of one wall: the depth is never divided by the length of the slope.
    let normal = wall.normal;
    let moved = d + normal * depth;
    let along = moved - normal * dot(moved, normal);
    let taken = min(u.friction * depth / max(sqrt(dot(along, along)), LENGTH_FLOOR_MM), 1.0);
    return vec4<f32>(normal * depth - along * taken, 1.0);
}

// `gpu::solver::WORKGROUP_SIZE`.
@compute @workgroup_size(64)
fn finish_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&pos) {
        return;
    }
    // `apply_touch_main`: the mean of what the contacts gave the vertex.
    var got: array<f32, 7>;
    for (var k = 0u; k < 7u; k++) {
        got[k] = f32(atomicLoad(&push[8u * i + k])) / PUSH_PER_MM;
        atomicStore(&push[8u * i + k], 0);
    }
    let before = f32(atomicLoad(&push[8u * i + 7u])) / PUSH_PER_MM;
    let own = delta[i];
    atomicStore(&push[8u * i + 7u], i32(round(max(own.w + got[3], min(before * LOAD_KEEP, LOAD_KEPT_MOST)) * PUSH_PER_MM)));
    let start = pos[i];
    var p = start.xyz;
    var d = disp[i].xyz;
    var spare = vec3<f32>(0.0);
    if start.w > 0.0 {
        let sum = own + vec4<f32>(got[0], got[1], got[2], got[3]);
        if sum.w > 0.0 {
            let scale = min(sum.w, SPLIT_RELAX) * min(max(before, 1.0) / sum.w, 1.0);
            let moved = sum.xyz * scale;
            p += moved;
            d += moved;
            spare = vec3<f32>(got[4], got[5], got[6]) * scale;
        }
        // `collide_main`: the second time finds the vertex where the first left it.
        for (var k = 0u; k < SKIN_PASSES; k++) {
            let out = pushed(p, d);
            if out.w != 0.0 {
                p += out.xyz;
                d += out.xyz;
            }
        }
        pos[i] = vec4<f32>(p, start.w);
    }
    // `settle_main`. The hand reads `delta` at the start of the next substep.
    delta[i] = vec4<f32>(spare, 0.0);
    let size = length(spare);
    if size > 0.0 {
        let way = spare / size;
        d -= way * clamp(dot(d, way), 0.0, size);
    }
    disp[i] = vec4<f32>(d, 0.0);
    // `velocity_main`.
    let scale = u.inv_dt * u.keep;
    vel[i] = vec4<f32>(d * scale, 0.0);
}
