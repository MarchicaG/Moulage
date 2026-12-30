// Second half of a gather (M4-T13): the correction gathered in `delta` moves the vertex, in
// the position and in the displacement of the substep. The reference is
// `mou_sim::cpu::apply_delta`. It follows `bend.wgsl` (a gather cannot write the positions
// it reads).
//
// One invocation per vertex. Three storage buffers (`PASSES`, "apply"), bound for exactly
// the vertices of the garment.

@group(0) @binding(0) var<storage, read_write> pos: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> disp: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> delta: array<vec4<f32>>;

// `gpu::solver::WORKGROUP_SIZE`.
@compute @workgroup_size(64)
fn apply_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&pos) {
        return;
    }
    let d = delta[i].xyz;
    let p = pos[i];
    pos[i] = vec4<f32>(p.xyz + d, p.w);
    disp[i] = vec4<f32>(disp[i].xyz + d, 0.0);
}
