// NOT the pass of the product: `src/shaders/collide.wgsl` with the field read through a
// linear sampler instead of eight `textureLoad`, kept to measure what that would cost and
// how far it would be from the reference (`tests/gpu_collide.rs`, M4-T15).
//
// A sampler gives the value of the blend and not its slope. The slope of the reference is
// the derivative of the blend inside the cell, so it takes the blend on the two faces of
// the cell across each axis: six samples, each a bilinear blend of four texels done by the
// hardware with its fixed-point weights. The value is the blend of the two faces across x.
// Everything after the field is the pass of the product, word for word.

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
@group(0) @binding(5) var linear: sampler;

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

// The field at the grid coordinate `c` (in nodes, within the box): the texture is exactly
// the grid, and node `n` is at the centre of texel `n`.
fn at(c: vec3<f32>) -> f32 {
    let uvw = (c + 0.5) / vec3<f32>(textureDimensions(sdf));
    return textureSampleLevel(sdf, linear, uvw, 0.0).x;
}

// `a + (b − a) · t`, as the reference writes it: not `mix`, which may be `a·(1 − t) + b·t`.
fn blend(a: f32, b: f32, t: f32) -> f32 {
    return a + (b - a) * t;
}

// `gpu::solver::WORKGROUP_SIZE`.
@compute @workgroup_size(64)
fn collide_sampled_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&pos) {
        return;
    }
    let q = pos[i];
    if q.w <= 0.0 {
        return;
    }
    let p = q.xyz;

    // The blend of the field on the two faces of the cell across each axis.
    let g = (p - field.origin) * field.inv_step;
    let cx = cell(g.x, field.dims.x);
    let cy = cell(g.y, field.dims.y);
    let cz = cell(g.z, field.dims.z);
    let c = vec3<f32>(f32(cx.low) + cx.t, f32(cy.low) + cy.t, f32(cz.low) + cz.t);
    let x0 = at(vec3<f32>(f32(cx.low), c.y, c.z));
    let x1 = at(vec3<f32>(f32(cx.high), c.y, c.z));
    let y0 = at(vec3<f32>(c.x, f32(cy.low), c.z));
    let y1 = at(vec3<f32>(c.x, f32(cy.high), c.z));
    let z0 = at(vec3<f32>(c.x, c.y, f32(cz.low)));
    let z1 = at(vec3<f32>(c.x, c.y, f32(cz.high)));
    let distance = blend(x0, x1, cx.t);

    let depth = u.thickness - distance;
    // Not `depth <= 0`: a vertex that is not a number is left alone, as the reference
    // leaves it (its field is "far" there).
    if !(depth > 0.0) {
        return;
    }

    let dx = x1 - x0;
    let dy = y1 - y0;
    let dz = z1 - z0;
    let slope = vec3<f32>(
        select(0.0, dx, cx.inside),
        select(0.0, dy, cy.inside),
        select(0.0, dz, cz.inside),
    ) * field.inv_step;
    // The direction only: the depth is never divided by the length of the slope, which in
    // a crease of the skin is well under one. Where there is no slope, up.
    let steep = sqrt(dot(slope, slope));
    var normal = vec3<f32>(0.0, 1.0, 0.0);
    if steep > SLOPE_FLOOR {
        normal = slope * (1.0 / steep);
    }

    let d = disp[i].xyz;
    let moved = d + normal * depth;
    let along = moved - normal * dot(moved, normal);
    let taken = min(u.friction * depth / max(sqrt(dot(along, along)), LENGTH_FLOOR_MM), 1.0);
    let correction = normal * depth - along * taken;
    pos[i] = vec4<f32>(p + correction, q.w);
    disp[i] = vec4<f32>(d + correction, 0.0);
}
