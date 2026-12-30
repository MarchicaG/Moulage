// Pass 1 of a substep (M4-T13): gravity into the velocity, the velocity into the
// displacement of the substep and into the position. The reference is
// `mou_sim::cpu::predict`: the same operations in the same order.
//
// One invocation per vertex; a pinned vertex (`pos.w` = 0) stays and is stopped. Three
// storage buffers (`PASSES`, "predict"), bound for exactly the vertices of the garment: the
// invocations past `arrayLength`, in the last workgroup, do nothing.

// `mou_sim::cpu::Uniforms`, 64 bytes: the same block for every pass of a step.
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

@group(0) @binding(0) var<uniform> u: Uniforms;
// xyz mm; w the inverse nodal area, 0 = pinned.
@group(0) @binding(1) var<storage, read_write> pos: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> vel: array<vec4<f32>>;
// The displacement since the start of the substep: what the velocity is read from (D65).
@group(0) @binding(3) var<storage, read_write> disp: array<vec4<f32>>;

// `gpu::solver::WORKGROUP_SIZE`.
@compute @workgroup_size(64)
fn predict_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&pos) {
        return;
    }
    let p = pos[i];
    if p.w > 0.0 {
        let v = vel[i].xyz + u.gravity_dt;
        let d = v * u.dt;
        vel[i] = vec4<f32>(v, 0.0);
        disp[i] = vec4<f32>(d, 0.0);
        pos[i] = vec4<f32>(p.xyz + d, p.w);
    } else {
        vel[i] = vec4<f32>(0.0);
        disp[i] = vec4<f32>(0.0);
    }
}
