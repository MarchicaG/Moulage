// The hash table of the contact pass (AC-T05; plan `docs/plans/autocollisione.md` §8,
// AC-D6, AC-D7, AC-D16): count the items of every bucket, turn the counts into offsets with
// an exclusive prefix sum in three dispatches, then put every item in its bucket
// (`cells_fill`). The first four entry points are the probe of the atomics
// (`gpu::cells`, `tests/gpu_cells.rs`, `apps/web/e2e/atomics.spec.ts`); the contact runs
// all five (`gpu::touch`), after `touch_items.wgsl` has written the items.
//
// An item is the integer cell of the centroid of a triangle or of the middle of an edge
// (`xyz`), and in `w` the section of the table it goes in, or a negative number for an item
// that is in no bucket (a flat triangle, an edge of no length). The table is cut in
// `2^shift` sections of the same size, one per kind of item, so that a bucket holds one
// kind (AC-D16: one table with two sections, the same dispatches): the probes have one
// section and `w` = 0. The bucket of an item inside its section is `x` plus the hash of
// `(y, z)` of Teschner et al., "Optimized Spatial Hashing for Collision Detection of Deformable
// Objects" (VMV 2003), two large primes and an exclusive or, masked to the section: the cells of
// a row along x are side by side in the table, and whoever wants a few of them reads one stretch
// of items at two loads (`near_main`, `near_edges_main`). The oracle on the CPU hashes `x` too
// (`touch::bucket_of`): the lists do not depend on it. Integer arithmetic only.
//
// AC-D7: the atomics only add, load and store integers (no compare-exchange). The order in
// which the invocations add to a bucket is not determined, but a sum of integers does not
// depend on it: the counts, and so the offsets, are the same bytes on every run.
//
// `cells` holds `table + 1` words. After `cells_count` word `b < table` is the count of
// bucket `b`; after the three scan passes it is the offset of the first item of bucket `b`
// and word `table` is the item count (the end of the last bucket, CSR). It must be zero
// before `cells_count` (the encoder of the probe clears it, `touch_items.wgsl` does for the
// contact). At most four storage buffers, under the eight of WebGPU; the parameters are a
// uniform, nothing per dispatch.
//
// `cells_fill` hands every item its place: it adds one to the word of its bucket and writes
// the item where the word pointed. The places inside a bucket are given in the order the
// invocations happen to run, so the order of the items of a bucket is not determined; their
// set is, and whoever reads the table must not depend on the order (AC-D7: the lists are
// ordered by distance and index). After it word `b` is the **end** of bucket `b`, which is
// the start of bucket `b + 1`: bucket `b` is `cell_items[cells[b − 1] .. cells[b]]`, from 0
// for the first.
//
// The prefix sum (§8: no long loop in one thread but the scan of the block totals):
//   1. `cells_scan_blocks`: a workgroup per block of 256 buckets scans its block in workgroup
//      memory (Hillis and Steele, "Data parallel algorithms", CACM 1986: log2(256) = 8 steps
//      of "add the element `d` back", double-buffered) and writes the exclusive prefix within
//      the block back, and the block's total to `block_sums`;
//   2. `cells_scan_totals`: one invocation turns the block totals into an exclusive prefix
//      (table / 256 of them: 256 for a table of 65 536) and writes the total at `cells[table]`;
//   3. `cells_add_offsets`: every bucket adds the offset of its block.

struct Params {
    // Items in `items` (the buffer may be longer).
    item_count: u32,
    // Buckets − 1; the bucket count is a power of two.
    mask: u32,
    // Blocks of `BLOCK` buckets: ceil((mask + 1) / BLOCK).
    block_count: u32,
    // The table is `2^shift` sections of `(mask + 1) >> shift` buckets; 0 for one.
    shift: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> items: array<vec4<i32>>;
@group(0) @binding(2) var<storage, read_write> cells: array<atomic<u32>>;
@group(0) @binding(3) var<storage, read_write> block_sums: array<u32>;
// One item per place: the items grouped by bucket (`cells_fill` only).
@group(0) @binding(4) var<storage, read_write> cell_items: array<u32>;

// `gpu::cells::BLOCK`: buckets per block of the scan, the workgroup size of every pass.
const BLOCK: u32 = 256u;

var<workgroup> scan_a: array<u32, 256>;
var<workgroup> scan_b: array<u32, 256>;

// The bucket of an item that is in one (`w` ≥ 0): its hash inside its section.
fn bucket_of(item: vec4<i32>) -> u32 {
    let c = bitcast<vec3<u32>>(item.xyz);
    // u32 products wrap, as `wrapping_mul` on the CPU.
    let hash = c.x + ((c.y * 19349663u) ^ (c.z * 83492791u));
    let section = params.mask >> params.shift;
    return (hash & section) + u32(item.w) * (section + 1u);
}

@compute @workgroup_size(256)
fn cells_count(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= params.item_count {
        return;
    }
    let item = items[i];
    if item.w < 0 {
        return;
    }
    atomicAdd(&cells[bucket_of(item)], 1u);
}

@compute @workgroup_size(256)
fn cells_scan_blocks(
    @builtin(local_invocation_index) local: u32,
    @builtin(workgroup_id) group: vec3<u32>,
) {
    let table = params.mask + 1u;
    let b = group.x * BLOCK + local;
    var count = 0u;
    if b < table {
        count = atomicLoad(&cells[b]);
    }
    scan_a[local] = count;
    workgroupBarrier();
    // Inclusive scan, double-buffered so that no step reads what it writes. The loop bound
    // is a constant and the branches are on `local` only around plain reads: every
    // invocation reaches every barrier (uniform control flow).
    var from_a = true;
    for (var d = 1u; d < BLOCK; d = d * 2u) {
        if from_a {
            var v = scan_a[local];
            if local >= d {
                v += scan_a[local - d];
            }
            scan_b[local] = v;
        } else {
            var v = scan_b[local];
            if local >= d {
                v += scan_b[local - d];
            }
            scan_a[local] = v;
        }
        from_a = !from_a;
        workgroupBarrier();
    }
    // Eight steps: the inclusive sums are back in `scan_a`.
    let inclusive = scan_a[local];
    if b < table {
        atomicStore(&cells[b], inclusive - count);
    }
    if local == BLOCK - 1u {
        block_sums[group.x] = inclusive;
    }
}

@compute @workgroup_size(1)
fn cells_scan_totals() {
    var sum = 0u;
    for (var k = 0u; k < params.block_count; k++) {
        let total = block_sums[k];
        block_sums[k] = sum;
        sum += total;
    }
    atomicStore(&cells[params.mask + 1u], sum);
}

@compute @workgroup_size(256)
fn cells_add_offsets(
    @builtin(local_invocation_index) local: u32,
    @builtin(workgroup_id) group: vec3<u32>,
) {
    let b = group.x * BLOCK + local;
    if b > params.mask {
        return;
    }
    // A plain add (load then store): one invocation per bucket, nobody else writes it here.
    atomicStore(&cells[b], atomicLoad(&cells[b]) + block_sums[group.x]);
}

@compute @workgroup_size(256)
fn cells_fill(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= params.item_count {
        return;
    }
    let item = items[i];
    if item.w < 0 {
        return;
    }
    // The word of the bucket is where its next item goes; no two invocations get the same.
    let at = atomicAdd(&cells[bucket_of(item)], 1u);
    cell_items[at] = i;
}
