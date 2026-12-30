// The items of the hash table of the contact of cloth on cloth (AC-T05; AC-D5, AC-D16): the
// first dispatch of a refresh of the lists. The reference is `mou_sim::touch::fill_table`
// and `fill_edge_table`, less the table itself, which `cells.wgsl` makes from these items.
//
// One invocation per item: the triangles first, then the edges. A triangle goes in the cell
// of its centroid, cells of side `touch.cell`, in section 0 of the table; an edge in the
// cell of its middle, cells of side `touch.edge_cell`, in section 1. A flat triangle
// (`TOUCH_FLAT`: it has no normal and is no contact) and an edge of no length are in no
// bucket: `w` = −1. The same invocations zero the table, which `cells_count` wants at zero:
// the dispatch covers the larger of the items and the buckets.
//
// Five storage buffers (`TOUCH_PASSES`, "touch_items").

// `gpu::touch::TouchBlock`, 48 bytes: written when the garment or the fabric changes.
struct Touch {
    // Distance kept between two layers, mm.
    thickness: f32,
    friction: f32,
    // A triangle or an edge farther than this is in no row, mm.
    reach: f32,
    // Side of a cell of the triangles, mm.
    cell: f32,
    // Side of a cell of the edges, mm.
    edge_cell: f32,
    // Buckets of a section of the table − 1; a power of two.
    mask: u32,
    // Entries of a row in use, at most 16.
    slots: u32,
    triangles: u32,
    edges: u32,
    // Always 0 (`touch.wgsl`, `ex`).
    zero: u32,
    _pad1: u32,
    _pad2: u32,
}

@group(0) @binding(0) var<uniform> touch: Touch;
@group(0) @binding(1) var<storage, read> pos: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> indices: array<u32>;
// The two ends of an edge, the lower first, and the welded class of each.
@group(0) @binding(3) var<storage, read> edge_ends: array<vec4<u32>>;
@group(0) @binding(4) var<storage, read_write> items: array<vec4<i32>>;
// The table of `cells.wgsl`: zeroed here, plain words (nobody else runs).
@group(0) @binding(5) var<storage, read_write> cells: array<u32>;
// A ball round every item: the centroid of a triangle and how far its corners are, the
// middle of an edge and half its length. What the rows ask of all that a cell holds before
// they look at the item itself.
@group(0) @binding(6) var<storage, read_write> balls: array<vec4<f32>>;

// The cells of the edges are this many times smaller than those of the block, as in
// `touch_edges.wgsl`, which says why.
const CELL_SPLIT: f32 = 2.0;
// `touch::TOUCH_FLAT`.
const TOUCH_FLAT: f32 = 1e-3;
// `cpu::LENGTH_FLOOR_MM`.
const LENGTH_FLOOR_MM: f32 = 1e-6;

// `touch::cell_of`.
fn cell_of(p: vec3<f32>, side: f32) -> vec3<i32> {
    return vec3<i32>(floor(p / side));
}

// `gpu::solver::WORKGROUP_SIZE`.
@compute @workgroup_size(64)
fn items_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i < 2u * (touch.mask + 1u) {
        cells[i] = 0u;
    }
    if i < touch.triangles {
        let a = pos[indices[3u * i]].xyz;
        let b = pos[indices[3u * i + 1u]].xyz;
        let c = pos[indices[3u * i + 2u]].xyz;
        let ab = b - a;
        let ac = c - a;
        let n = cross(ab, ac);
        let bc = ac - ab;
        let centre = (a + b + c) / 3.0;
        let ga = a - centre;
        let gb = b - centre;
        let gc = c - centre;
        balls[i] = vec4<f32>(centre, sqrt(max(max(dot(ga, ga), dot(gb, gb)), dot(gc, gc))));
        let longest = max(max(dot(ab, ab), dot(ac, ac)), dot(bc, bc));
        // `touch::foot` of the triangle itself: flat under a thousandth of its longest side.
        if dot(n, n) > TOUCH_FLAT * TOUCH_FLAT * longest * longest {
            items[i] = vec4<i32>(cell_of(centre, touch.cell), 0);
        } else {
            items[i] = vec4<i32>(0, 0, 0, -1);
        }
    } else if i < touch.triangles + touch.edges {
        let ends = edge_ends[i - touch.triangles];
        let pa = pos[ends.x].xyz;
        let pb = pos[ends.y].xyz;
        let half = 0.5 * length(pb - pa);
        // Half of a number is that number exactly: the middle is the same bits however
        // the product and the sum are joined.
        let middle = pa + (pb - pa) * 0.5;
        balls[i] = vec4<f32>(middle, half);
        if half > LENGTH_FLOOR_MM {
            items[i] = vec4<i32>(cell_of(middle, touch.edge_cell / CELL_SPLIT), 1);
        } else {
            items[i] = vec4<i32>(0, 0, 0, -1);
        }
    }
}
