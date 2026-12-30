// Which triangle of the garment a ray meets first (`mou_sim::grab::pick`), without the
// positions leaving the GPU: three dispatches, and sixteen bytes to read.
//
// `pick_near_main`, a triangle an invocation: the least distance along the ray, as the
// bits of a positive `f32`, which order as the numbers do. `pick_first_main`, the same
// invocations: of the triangles whose distance is within `PICK_TIE` of it, the lowest
// index (two entry points may round a distance differently by a unit: the margin covers
// it). `pick_done_main`, once: the hit of that triangle into `result`, and `best` as new.

struct Ray {
    origin: vec3<f32>,
    triangles: u32,
    direction: vec3<f32>,
    _pad: u32,
}

@group(0) @binding(0) var<uniform> ray: Ray;
@group(0) @binding(1) var<storage, read> pos: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> indices: array<u32>;
// `[least distance, lowest triangle]`, all ones when nothing is hit.
@group(0) @binding(3) var<storage, read_write> best: array<atomic<u32>, 2>;
// `[triangle, t, u, v]`, the last three the bits of `f32`; the triangle all ones: no hit.
@group(0) @binding(4) var<storage, read_write> result: array<u32, 4>;

const NONE: u32 = 0xffffffffu;
// `grab::PICK_FLAT`, `grab::PICK_TIE`, `grab::PICK_EDGE`.
const PICK_FLAT: f32 = 1e-7;
const PICK_TIE: u32 = 8u;
const PICK_EDGE: f32 = 1e-3;

struct Hit {
    ok: bool,
    t: f32,
    u: f32,
    v: f32,
}

// Möller and Trumbore 1997, from either side: `grab::ray_triangle`.
fn hit_of(triangle: u32) -> Hit {
    var out = Hit(false, 0.0, 0.0, 0.0);
    let a = pos[indices[3u * triangle]].xyz;
    let b = pos[indices[3u * triangle + 1u]].xyz;
    let c = pos[indices[3u * triangle + 2u]].xyz;
    let e1 = b - a;
    let e2 = c - a;
    let p = cross(ray.direction, e2);
    let det = dot(e1, p);
    let scale = length(e1) * length(e2) * length(ray.direction);
    if !(abs(det) > PICK_FLAT * scale) {
        return out;
    }
    let s = ray.origin - a;
    let u = dot(s, p) / det;
    let q = cross(s, e1);
    let v = dot(ray.direction, q) / det;
    let t = dot(e2, q) / det;
    // A ray that passes the triangle within `PICK_EDGE` meets it, on its border.
    out.ok = u >= -PICK_EDGE && v >= -PICK_EDGE && u + v <= 1.0 + PICK_EDGE && t > 0.0;
    let on_u = max(u, 0.0);
    let on_v = max(v, 0.0);
    let over = max(on_u + on_v, 1.0);
    out.t = t;
    out.u = on_u / over;
    out.v = on_v / over;
    return out;
}

@compute @workgroup_size(64)
fn pick_near_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= ray.triangles {
        return;
    }
    let hit = hit_of(id.x);
    if hit.ok {
        atomicMin(&best[0], bitcast<u32>(hit.t));
    }
}

@compute @workgroup_size(64)
fn pick_first_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= ray.triangles {
        return;
    }
    let hit = hit_of(id.x);
    let nearest = atomicLoad(&best[0]);
    if hit.ok && nearest != NONE && bitcast<u32>(hit.t) <= nearest + PICK_TIE {
        atomicMin(&best[1], id.x);
    }
}

@compute @workgroup_size(1)
fn pick_done_main() {
    let triangle = atomicLoad(&best[1]);
    atomicStore(&best[0], NONE);
    atomicStore(&best[1], NONE);
    if triangle == NONE {
        result = array<u32, 4>(NONE, 0u, 0u, 0u);
        return;
    }
    let hit = hit_of(triangle);
    result = array<u32, 4>(triangle, bitcast<u32>(hit.t), bitcast<u32>(hit.u), bitcast<u32>(hit.v));
}
