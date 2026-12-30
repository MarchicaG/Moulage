// Last pass of a substep (M4-T13, D65): the velocity is the displacement of the substep
// over its duration, less the damping. The reference is `mou_sim::cpu::velocity`.
//
// The displacement collects the corrections themselves: the velocity never comes from the
// difference of two large positions.
//
// One invocation per vertex. Two storage buffers (`PASSES`, "velocity"), bound for exactly
// the vertices of the garment.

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
@group(0) @binding(1) var<storage, read> disp: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> vel: array<vec4<f32>>;

// `gpu::solver::WORKGROUP_SIZE`.
@compute @workgroup_size(64)
fn velocity_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&vel) {
        return;
    }
    let scale = u.inv_dt * u.keep;
    vel[i] = vec4<f32>(disp[i].xyz * scale, 0.0);
}
