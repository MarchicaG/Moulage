// Whether the lists of the contact of cloth on cloth must be made again (AC-T08): they are
// when a vertex is farther than `touch.moved` from where it was when they were last made.
// The answer never leaves the GPU: it is the workgroup counts of the dispatches of the
// refresh, which are indirect and read them from `gate`. Closed, the gate holds zeros and
// a refresh does nothing.
//
// `gate`, words: `[0, 9)` the workgroup counts of the nine dispatches of a refresh, written
// once when the buffers are bound; from word 12, nine records `(x, 1, 1)` that the indirect
// dispatches read, `x` zero while the gate is closed.
//
// A refresh that may be skipped is `moved_main`, the nine indirect dispatches, `keep_main`,
// `close_main`. One that may not (new lists) is `force_main`, the nine dispatches, direct,
// `keep_main`, `close_main`.

struct Touch {
    thickness: f32,
    friction: f32,
    reach: f32,
    cell: f32,
    edge_cell: f32,
    mask: u32,
    slots: u32,
    triangles: u32,
    edges: u32,
    zero: u32,
    // How far a vertex may go from where the lists saw it before they are made again, mm.
    moved: f32,
    _pad: u32,
}

@group(0) @binding(0) var<uniform> touch: Touch;
@group(0) @binding(1) var<storage, read> pos: array<vec4<f32>>;
// Where every vertex was when the lists were last made.
@group(0) @binding(2) var<storage, read_write> kept: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> gate: array<atomic<u32>>;

const DISPATCHES: u32 = 9u;
const RECORDS: u32 = 12u;

// Every invocation that opens the gate stores the same words: the order does not matter.
fn open() {
    for (var k = 0u; k < DISPATCHES; k++) {
        atomicStore(&gate[RECORDS + 3u * k], atomicLoad(&gate[k]));
    }
}

@compute @workgroup_size(64)
fn moved_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&pos) {
        return;
    }
    let d = pos[i].xyz - kept[i].xyz;
    // Written so that what is not a number opens the gate too.
    if !(dot(d, d) <= touch.moved * touch.moved) {
        open();
    }
}

@compute @workgroup_size(1)
fn force_main() {
    open();
}

// After the refresh: the positions the lists were made from, if they were made.
@compute @workgroup_size(64)
fn keep_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&pos) || atomicLoad(&gate[RECORDS]) == 0u {
        return;
    }
    kept[i] = pos[i];
}

@compute @workgroup_size(1)
fn close_main() {
    for (var k = 0u; k < DISPATCHES; k++) {
        atomicStore(&gate[RECORDS + 3u * k], 0u);
    }
}
