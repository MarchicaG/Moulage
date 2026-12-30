// Third pass of the contact of cloth on cloth (AC-T06; AC-D1, AC-D16): the mean of what the
// contacts gave every vertex moves it, in the position and in the displacement of the
// substep. The reference is the end of `mou_sim::touch::touch_tuned` with
// `TouchTuning::GPU`. It follows `touch.wgsl` and `touch_edges.wgsl` (a gather and a scatter
// cannot write the positions they read).
//
// A vertex has the sum of the corrections of its own contacts and the sum of their
// weights in `delta` (`f32`, from `touch.wgsl`) and what the other contacts scattered on it
// in `push`: `i32` in units of 1/65 536, the sum in mm and the weights (`touch::pushed`),
// then the sum of the parts that are no speed, of its own contacts too. Its correction is
// their sum: each was solved with the part of the mass its weight gives it out of those of the
// pass before (`touch::parts_of`; Tonge et al. 2012, "Mass splitting for jitter-free
// parallel rigid body simulation"). With more contacts than then, the sum is scaled back
// to the mean. A pinned vertex takes nothing. The sums of `push` are left at zero for the
// next substep, no dispatch clears them; word 7 is left with the weights of this pass, or
// with what is left of those before (`touch::TOUCH_LOAD_KEEP`).
//
// One invocation per vertex. Four storage buffers (`TOUCH_PASSES`, "apply_touch"), bound
// for exactly the vertices of the garment.

@group(0) @binding(0) var<storage, read_write> pos: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> disp: array<vec4<f32>>;
// In: the sum of the vertex's own contacts. Out: the part of what the contact moved the
// vertex by that is no speed, for `settle_main` at the end of the substep.
@group(0) @binding(2) var<storage, read_write> delta: array<vec4<f32>>;
// Only loads and stores here: one invocation per vertex, and nobody else runs.
@group(0) @binding(3) var<storage, read_write> push: array<atomic<i32>>;

// `touch::PUSH_PER_MM`.
const PUSH_PER_MM: f32 = 65536.0;
// `touch::TOUCH_SPLIT_RELAX`.
const SPLIT_RELAX: f32 = 1.2;
// `touch::TOUCH_LOAD_KEEP`.
const LOAD_KEEP: f32 = 0.95;
// `touch::TOUCH_LOAD_KEPT_MOST`.
const LOAD_KEPT_MOST: f32 = 2.0;

// `gpu::solver::WORKGROUP_SIZE`.
@compute @workgroup_size(64)
fn apply_touch_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&pos) {
        return;
    }
    var got: array<f32, 7>;
    for (var k = 0u; k < 7u; k++) {
        got[k] = f32(atomicLoad(&push[8u * i + k])) / PUSH_PER_MM;
        atomicStore(&push[8u * i + k], 0);
    }
    let before = f32(atomicLoad(&push[8u * i + 7u])) / PUSH_PER_MM;
    let p = pos[i];
    let own = delta[i];
    atomicStore(&push[8u * i + 7u], i32(round(max(own.w + got[3], min(before * LOAD_KEEP, LOAD_KEPT_MOST)) * PUSH_PER_MM)));
    delta[i] = vec4<f32>(0.0);
    if !(p.w > 0.0) {
        return;
    }
    let sum = own + vec4<f32>(got[0], got[1], got[2], got[3]);
    if sum.w > 0.0 {
        let scale = min(sum.w, SPLIT_RELAX) * min(max(before, 1.0) / sum.w, 1.0);
        let d = sum.xyz * scale;
        pos[i] = vec4<f32>(p.xyz + d, p.w);
        disp[i] = vec4<f32>(disp[i].xyz + d, 0.0);
        delta[i] = vec4<f32>(vec3<f32>(got[4], got[5], got[6]) * scale
, 0.0);
    }
}

// The end of a substep with the contact, after the skin and before the velocity
// (`touch::settle`, the same operations): the contact is perfectly inelastic. `d` is the
// mean of the parts of the corrections that stopped no approach, a repair of the position
// alone. Along it the displacement of the substep, which the velocity is read from, loses
// `clamp(c, 0, |d|)` of `c`, what is left of it at the end of the substep; the friction,
// which has no part in `d`, is not given back. The position keeps the correction whole.
// It is taken here and not above so that a vertex the contact presses into the skin, and
// the skin pushes back, has the two counted together.
//
// One invocation per vertex, on the bind group of `apply_touch_main`.
@compute @workgroup_size(64)
fn settle_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&disp) {
        return;
    }
    let d = delta[i].xyz;
    let size = length(d);
    if size > 0.0 {
        let way = d / size;
        let moved = disp[i].xyz;
        disp[i] = vec4<f32>(moved - way * clamp(dot(moved, way), 0.0, size), 0.0);
    }
}
