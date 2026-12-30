// The cloth taken with the mouse (`mou_sim::grab`): the vertices of a small list follow a
// target, each with the offset it had from the point taken, by a share of the gap and no
// more than a step of fixed length. Once a substep, after the prediction; the strain, the
// seams, the contact and the skin come after and have the last word. With the contact of
// cloth on cloth that step is shorter, for the whole list alike, where the cloth within
// reach of the hand is pressed into another layer.
//
// `seize_main` measures the offsets where the garment is, once, when the cloth is taken.
// A vertex is in the list once: no two invocations write the same one.

struct Grab {
    // Where the point taken must go, mm.
    target_point: vec3<f32>,
    // Entries of the list in use.
    count: u32,
    // The point taken, where it was when it was taken, mm.
    anchor: vec3<f32>,
    // `grab::GRAB_STIFFNESS`.
    stiffness: f32,
    // `grab::GRAB_STEP_MAX_MM`.
    step_max: f32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

// `grab::GrabVertex`.
struct GrabVertex {
    offset: vec3<f32>,
    weight: f32,
    index: u32,
    // Of the shader alone, in the padding: what this entry feels in the substep
    // (`felt_by`), for the others of the list to read after the barrier.
    felt: f32,
    _pad1: u32,
    _pad2: u32,
}

@group(0) @binding(0) var<uniform> grab: Grab;
@group(0) @binding(1) var<storage, read_write> pos: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> disp: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> list: array<GrabVertex>;
// `grab_yielding_main` only: what the contact of the last substep repaired of every vertex
// that was no approach, mm (`apply_touch.wgsl`).
@group(0) @binding(4) var<storage, read> delta: array<vec4<f32>>;
// `grab_yielding_main` only: the rows of the contact, `SLOTS` triangles a vertex
// (`touch.wgsl`), and the triangles of the garment.
@group(0) @binding(5) var<storage, read> near: array<u32>;
@group(0) @binding(6) var<storage, read> tris: array<u32>;

// `grab::GRAB_YIELD_FROM_MM`, `GRAB_YIELD_MM`.
const YIELD_FROM: f32 = 0.02;
const YIELD_MM: f32 = 0.1;

// `touch::TOUCH_SLOTS`, `TOUCH_NONE`, `TOUCH_BACK`.
const SLOTS: u32 = 16u;
const NONE: u32 = 0xffffffffu;
const BACK: u32 = 0x80000000u;

// What is not a number moves nothing.
const NOT_A_NUMBER: f32 = 1e30;

// The repair of vertex `v` that stopped no approach, mm.
fn spare_of(v: u32) -> f32 {
    if v >= arrayLength(&delta) {
        return 0.0;
    }
    return length(delta[v].xyz);
}

// `grab::felt` for entry `k` alone: the vertex and the corners of the triangles in its row.
fn felt_by(k: u32) -> f32 {
    let i = list[k].index;
    if i >= arrayLength(&delta) {
        return 0.0;
    }
    var most = spare_of(i);
    let base = SLOTS * i;
    if base + SLOTS > arrayLength(&near) {
        return most;
    }
    for (var slot = 0u; slot < SLOTS; slot++) {
        let entry = near[base + slot];
        if entry == NONE {
            break;
        }
        let first = 3u * (entry & ~BACK);
        if first + 2u >= arrayLength(&tris) {
            continue;
        }
        for (var c = 0u; c < 3u; c++) {
            most = max(most, spare_of(tris[first + c]));
        }
    }
    return most;
}

// Entry `k` of the list, moved by `most` at most.
fn hold(k: u32, most: f32) {
    if k >= grab.count || k >= arrayLength(&list) {
        return;
    }
    let entry = list[k];
    let i = entry.index;
    if i >= arrayLength(&pos) {
        return;
    }
    let p = pos[i];
    // Pinned.
    if p.w <= 0.0 {
        return;
    }
    let gap = grab.target_point + entry.offset - p.xyz;
    var shift = gap * (grab.stiffness * entry.weight);
    let far = length(shift);
    if !(far < NOT_A_NUMBER) {
        return;
    }
    if far > most {
        shift *= most / far;
    }
    pos[i] = vec4<f32>(p.xyz + shift, p.w);
    let d = disp[i];
    disp[i] = vec4<f32>(d.xyz + shift, d.w);
}

@compute @workgroup_size(64)
fn grab_main(@builtin(global_invocation_id) id: vec3<u32>) {
    hold(id.x, grab.step_max);
}

// With the contact of cloth on cloth: the hand gives as one where the cloth within its
// reach is pressed into another layer (`grab::felt`, `grab::step_max`).
//
// Every entry works out what it feels and leaves it in the list; past the barrier each
// reads what the others left and takes the most. The list is the work of one workgroup
// (`gpu::grab::SLOTS`), so the barrier holds for all of it. The list and not memory of the
// workgroup: a pipeline with such memory costs wgpu an allocation at every `set_pipeline`
// on Metal (measured in `app_cloth_no_alloc`).
@compute @workgroup_size(64)
fn grab_yielding_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let k = id.x;
    let count = min(grab.count, arrayLength(&list));
    if k < count {
        list[k].felt = felt_by(k);
    }
    storageBarrier();
    var felt = 0.0;
    for (var j = 0u; j < count; j++) {
        felt = max(felt, list[j].felt);
    }
    hold(k, grab.step_max * (1.0 - clamp((felt - YIELD_FROM) / YIELD_MM, 0.0, 1.0)));
}

@compute @workgroup_size(64)
fn seize_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let k = id.x;
    if k >= grab.count || k >= arrayLength(&list) {
        return;
    }
    let i = list[k].index;
    if i >= arrayLength(&pos) {
        return;
    }
    list[k].offset = pos[i].xyz - grab.anchor;
}
