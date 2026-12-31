// The two halves of a garment that starts as its own mirror image fall as one
// (`mou_sim::mirror`): at the end of a step a vertex and its twin go where the mean of one and
// of the image of the other is, and take the mean of their speeds the same way. The reference
// is `mou_sim::cpu::mirror`.
//
// One invocation per vertex; the lower of a pair writes both, a vertex on the fold itself, so
// no vertex is written twice. Three storage buffers (`PASSES`, "mirror"), bound for exactly
// the vertices of the garment.

// `mou_sim::pack::RestVertex`, 16 bytes: `twin` is the twin of the vertex plus one, 0 for none.
struct Rest {
    uv: vec2<f32>,
    piece: u32,
    twin: u32,
}

@group(0) @binding(0) var<storage, read_write> pos: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> vel: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> rest: array<Rest>;

// `mou_sim::mirror::FLIP`: the middle of the body is the plane `x = 0`.
const FLIP = vec3<f32>(-1.0, 1.0, 1.0);

// `gpu::solver::WORKGROUP_SIZE`.
@compute @workgroup_size(64)
fn mirror_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    let count = arrayLength(&pos);
    if i >= count {
        return;
    }
    let twin = rest[i].twin;
    if twin == 0u {
        return;
    }
    let j = twin - 1u;
    if j < i || j >= count {
        return;
    }
    let a = pos[i];
    let b = pos[j];
    // A pinned vertex stays where it is, and its twin with it.
    if a.w == 0.0 || b.w == 0.0 {
        return;
    }
    let place = 0.5 * (a.xyz + b.xyz * FLIP);
    let speed = 0.5 * (vel[i].xyz + vel[j].xyz * FLIP);
    pos[i] = vec4<f32>(place, a.w);
    vel[i] = vec4<f32>(speed, 0.0);
    if j != i {
        pos[j] = vec4<f32>(place * FLIP, b.w);
        vel[j] = vec4<f32>(speed * FLIP, 0.0);
    }
}
