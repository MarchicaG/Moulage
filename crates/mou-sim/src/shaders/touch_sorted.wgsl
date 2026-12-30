// The balls round the items in the order of the buckets (`cells_fill`), after the table and
// before the rows: what a row walks is then one stretch of memory for every cell, and most
// of it is left out at one load each. Without it the balls are in the order of the items,
// and every candidate is two loads, the second anywhere in the buffer.
//
// One invocation per place. A place past the last item that is in a bucket holds a word of
// before, and nobody reads it. Three storage buffers (`TOUCH_PASSES`, "touch_sorted").

@group(0) @binding(0) var<storage, read> cell_items: array<u32>;
@group(0) @binding(1) var<storage, read> balls: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> sorted: array<vec4<f32>>;

// `gpu::solver::WORKGROUP_SIZE`.
@compute @workgroup_size(64)
fn sorted_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let k = id.x;
    if k >= arrayLength(&sorted) || k >= arrayLength(&cell_items) {
        return;
    }
    let item = cell_items[k];
    if item < arrayLength(&balls) {
        sorted[k] = balls[item];
    }
}
