// Vertex normals of the garment from its positions (M4-T10, D66): the renderer reads the
// buffer this pass writes, the positions never visit the CPU.
//
// One invocation per vertex, a gather: nobody else writes its element, so the pass needs
// no colours. For each corner of the vertex's row of the vertex → triangle table, in order,
// it adds (p1 − p0) × (p2 − p0) of the corner's triangle, its vertices in the order of
// `indices`: twice the area of the triangle along its normal, so the sum is the
// area-weighted normal (Max, "Weights for computing vertex normals from facet normals",
// JGT 1999, the area weighting; counter-clockwise triangles seen from the right side give
// normals towards the right side). The reference is `mou_sim::pack::write_normals`: same
// sum in the same order, same floor, same fallback.
//
// Five storage buffers, under the eight of WebGPU. `normals` and `pos` are bound for
// exactly the vertices of the garment (the buffers may be longer), so `arrayLength` is
// the vertex count and the invocations past it, in the last workgroup, do nothing.

@group(0) @binding(0) var<storage, read> pos: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read> indices: array<u32>;
// Row of vertex v: entries [offsets[v], offsets[v + 1]).
@group(0) @binding(2) var<storage, read> vert_tri_offsets: array<u32>;
// A corner: 3 · triangle + which of its three vertices.
@group(0) @binding(3) var<storage, read> vert_tri_entries: array<u32>;
@group(0) @binding(4) var<storage, read_write> normals: array<vec4<f32>>;

// `pack::NORMAL_FLOOR_MM2`: a sum shorter than this (twice an area, mm²) is no direction.
const NORMAL_FLOOR_MM2: f32 = 1e-12;
// `pack::NORMAL_FALLBACK`: up (D15); `w` is 0.
const NORMAL_FALLBACK: vec4<f32> = vec4<f32>(0.0, 1.0, 0.0, 0.0);

// `gpu::normals::WORKGROUP_SIZE`.
@compute @workgroup_size(64)
fn normals_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let v = id.x;
    if v >= arrayLength(&normals) {
        return;
    }
    let begin = vert_tri_offsets[v];
    let end = vert_tri_offsets[v + 1u];
    var sum = vec3<f32>(0.0);
    for (var k = begin; k < end; k++) {
        let first = 3u * (vert_tri_entries[k] / 3u);
        let p0 = pos[indices[first]].xyz;
        let p1 = pos[indices[first + 1u]].xyz;
        let p2 = pos[indices[first + 2u]].xyz;
        sum += cross(p1 - p0, p2 - p0);
    }
    let len = length(sum);
    var normal = NORMAL_FALLBACK;
    if len > NORMAL_FLOOR_MM2 {
        normal = vec4<f32>(sum / len, 0.0);
    }
    normals[v] = normal;
}
