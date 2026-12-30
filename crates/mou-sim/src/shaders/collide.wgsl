// The skin (M4-T15, D67): a vertex closer to it than the thickness of the cloth is pushed
// out along the slope of the distance field, and friction takes away what it moved along
// the skin. The reference is `mou_sim::cpu::collide` with `mou_sim::sdf::SdfGrid` as its
// collider: the same operations in the same order.
//
// The field is a 3D texture of half floats, one per node of a grid of `1 / inv_step` mm
// (`SdfGrid::bytes`), the distance from the skin in mm, negative inside. It is read with
// eight `textureLoad` and blended by hand, never with a sampler: the eight values are the
// very ones `SdfGrid::sample_slope` reads, the weights are whole `f32` and not the fixed
// point of a hardware filter, and the slope is the derivative of the same blend, taken from
// the same eight values. The texture may be larger than the grid: `dims` says how much of
// it is the field.
//
// Friction is Coulomb's on positions (Macklin et al. 2014, "Unified particle physics",
// eq. 24): of the displacement of the substep along the skin the contact takes at most
// `friction · depth`, all of it when it is shorter (the vertex sticks).
//
// Once the garment is on, a vertex a wall pushes into another is pushed out of both at once
// (D134): one more reading of the field, for the vertices on the skin alone.
//
// `finish.wgsl` has the same functions, word for word (`tests/gpu_touch.rs`): the end of a substep
// with the contact of cloth on cloth, this pass in it.
//
// One invocation per vertex. Two storage buffers (`PASSES`, "collide"), bound for exactly
// the vertices of the garment, one texture, no sampler.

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
@group(0) @binding(2) var<storage, read_write> pos: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> disp: array<vec4<f32>>;
@group(0) @binding(4) var sdf: texture_3d<f32>;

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
fn collide_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&pos) {
        return;
    }
    let q = pos[i];
    if q.w <= 0.0 {
        return;
    }
    let d = disp[i].xyz;
    let push = pushed(q.xyz, d);
    if push.w == 0.0 {
        return;
    }
    pos[i] = vec4<f32>(q.xyz + push.xyz, q.w);
    disp[i] = vec4<f32>(d + push.xyz, 0.0);
}
