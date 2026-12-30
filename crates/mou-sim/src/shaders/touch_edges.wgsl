// Cloth against cloth, an edge against the edges near it (AC-T05, AC-T06; variant V3 of the
// plan with the ends of the edges, AC-D12, AC-D13, AC-D16). Two entry points that share the
// closest points of two edges:
//
// - `near_edges_main`, at a refresh of the lists: the row of every edge is made again from
//   the second section of the hash table of `cells.wgsl`. The reference is
//   `mou_sim::touch::edge_row`.
// - `touch_edges_main`, in every substep after `touch.wgsl`: the contacts of every edge with
//   the edges of its row. The reference is `mou_sim::touch::touch_edges` with
//   `TouchTuning::GPU`: the contact of the two segments, past their ends too.
//
// Two edges. For `a b` and `c d`, with `u = b − a`, `v = d − c`, `r = a − c` and
// `n = u × v`, the two lines are closest at `P = a + s·u`, `Q = c + t·v` with
// `s = −(r × v)·n / |n|²`, `t = −(r × u)·n / |n|²` (Ericson 2005, §5.1.8, with the common
// normal as in Goldman 1990, "Intersection of two lines in three-space"), and
// `P − Q = (r·n̂)·n̂`. The pair is across when both points are inside their edges and the
// edges are not side by side (the sine of their angle over `EDGE_ACROSS`): then
// `C = σ·(P − Q)·n̂ − h ≥ 0`, with `σ = ±1` the side remembered in bit 31 of the entry. Not
// across but not side by side, the contact is that of the two segments (Ericson §5.1.9):
// `C = |P − Q| − h` on their true closest points, pushed along `(P − Q)/|P − Q|`; the
// height `r·n̂` still tells the side, kept while the two are closer than `TOUCH_KEEP`
// thicknesses. The four ends move by their gradients `1 − s`, `s`, `−(1 − t)`, `−t` times
// their weights over `Σ gradient²·w`, with the friction on what `P` moved against `Q`.
//
// What the ends get is a scatter, added to `push` in fixed point with `atomicAdd` as the
// reactions of `touch.wgsl` (AC-D7; `touch::push_of`). A pair is in the row of its lower
// edge, so each pair is solved once.
//
// One invocation per edge, which writes only its own row. `near_edges_main` binds six
// storage buffers, `touch_edges_main` five (`TOUCH_PASSES`).

// `gpu::touch::TouchBlock`, 48 bytes.
struct Touch {
    thickness: f32,
    friction: f32,
    reach: f32,
    cell: f32,
    edge_cell: f32,
    // Buckets of a section of the table − 1.
    mask: u32,
    slots: u32,
    triangles: u32,
    edges: u32,
    // Always 0: what `ex` mixes in.
    zero: u32,
    _pad1: u32,
    _pad2: u32,
}

@group(0) @binding(0) var<uniform> touch: Touch;
@group(0) @binding(1) var<storage, read> pos: array<vec4<f32>>;
// The two ends of an edge, the lower first, and the welded class of each.
@group(0) @binding(2) var<storage, read> edge_ends: array<vec4<u32>>;
// 16 entries per edge: an edge of a higher index, bit 31 the side; all ones after the last.
@group(0) @binding(3) var<storage, read_write> edge_near: array<u32>;
// `touch_edges_main` only.
@group(0) @binding(4) var<storage, read> disp: array<vec4<f32>>;
@group(0) @binding(5) var<storage, read_write> push: array<atomic<i32>>;
// `near_edges_main` only. Word `b` of `cells` is the end of bucket `b` (`cells_fill`).
@group(0) @binding(6) var<storage, read> cells: array<u32>;
@group(0) @binding(7) var<storage, read> cell_items: array<u32>;
@group(0) @binding(8) var<storage, read> items: array<vec4<i32>>;
// The balls round the items in the order of `cell_items` (`touch_sorted.wgsl`): of an edge
// its middle and half its length.
@group(0) @binding(9) var<storage, read> balls: array<vec4<f32>>;

// `touch::TOUCH_SLOTS`, `TOUCH_NONE`, `TOUCH_BACK`, `TOUCH_EDGE_FLAGS`.
const SLOTS: u32 = 16u;
const NONE: u32 = 0xffffffffu;
const BACK: u32 = 0x80000000u;
const FLAGS: u32 = 0xe0000000u;
// `touch::EDGE_ACROSS`, `TOUCH_KEEP`.
const EDGE_ACROSS: f32 = 0.25;
const TOUCH_KEEP: f32 = 0.5;
// `cpu::LENGTH_FLOOR_MM`, `DENOMINATOR_FLOOR`.
const LENGTH_FLOOR_MM: f32 = 1e-6;
const DENOMINATOR_FLOOR: f32 = 1e-20;
// `touch::PUSH_PER_MM`, and `PUSH_MAX_MM` times it.
const PUSH_PER_MM: f32 = 65536.0;
const PUSH_MOST: f32 = 4194304.0;
// `touch::TOUCH_DEEP`, `TOUCH_DEEP_WEIGHT`.
const DEEP: f32 = 0.5;
const DEEP_WEIGHT: f32 = 16.0;
// Past this a number is not one of a garment.
const NOT_A_NUMBER: f32 = 1e30;
// What the quick test of a cell leaves to spare, on the square of a distance (`touch.wgsl`).
const CULL_SLACK: f32 = 1.01;

// Whether the lists round as the reference on the CPU does. Off, they round as the backend
// does (a product and a sum may be fused, a quotient may be one unit off): a pair whose
// distance is within a rounding of the reach, of the keep or of another's may be in or out
// of a row where the oracle says otherwise, and nothing else changes. On, the rows are the
// oracle's to the bit, at a quarter more time: `Touch::exact` compiles this file with it,
// for the tests that hold the lists to the oracle.
const EXACT: bool = false;

// One operation, rounded once, as the oracle on the CPU rounds it. A compiler is free to
// join a product and a sum into one operation, or to add three numbers in another order,
// and then two distances that are equal on the CPU are not here: the rows would be the
// same edges in another order. Mixing in a number it cannot know (0, from the uniform
// block) makes it hand over the result of every operation as it is.
fn ex(x: f32) -> f32 {
    return bitcast<f32>(bitcast<u32>(x) ^ touch.zero);
}

fn ex3(x: vec3<f32>) -> vec3<f32> {
    return bitcast<vec3<f32>>(bitcast<vec3<u32>>(x) ^ vec3<u32>(touch.zero));
}

// The same, where it is asked for: `exact` is a constant where these are called, so the
// passes of a substep, which decide no row, are compiled without it and cost less.
fn exm(x: f32, exact: bool) -> f32 {
    if exact {
        return ex(x);
    }
    return x;
}

fn exm3(x: vec3<f32>, exact: bool) -> vec3<f32> {
    if exact {
        return ex3(x);
    }
    return x;
}

// `Vec3::dot` of glam: the three products added from the left.
fn dot_e(a: vec3<f32>, b: vec3<f32>, exact: bool) -> f32 {
    let p = exm3(a * b, exact);
    return exm(exm(p.x + p.y, exact) + p.z, exact);
}

// `Vec3::cross` of glam.
fn cross_e(a: vec3<f32>, b: vec3<f32>, exact: bool) -> vec3<f32> {
    return exm3(exm3(a.yzx * b.zxy, exact) - exm3(b.yzx * a.zxy, exact), exact);
}

// `x / y` rounded to the nearest, as the CPU divides. A GPU may give the quotient one unit
// of the last place off (a product by the reciprocal). The remainder `x − q·y` of a
// quotient that close is a number of the machine, and one fused operation gives it exactly
// (Boldo & Daumas 2003, "Representable correcting terms for possibly underflowing floating
// point operations"): the nearest quotient is the one with the smallest remainder, so step
// towards the true quotient while the remainder shrinks.
fn div_e(x: f32, y: f32, exact: bool) -> f32 {
    if !exact {
        return x / y;
    }
    var q = ex(x / y);
    var r = ex(fma(-q, y, x));
    for (var k = 0; k < 3; k++) {
        if r == 0.0 || !(abs(q) > 0.0) || !(abs(q) < NOT_A_NUMBER) {
            break;
        }
        // The true quotient is above `q` when the remainder and the divisor agree in sign.
        let up = (r > 0.0) == (y > 0.0);
        // The next number of the machine above or below: one more in the bits moves away
        // from zero.
        var bits = bitcast<u32>(q);
        if up == (q > 0.0) {
            bits += 1u;
        } else {
            bits -= 1u;
        }
        let next = bitcast<f32>(bits ^ touch.zero);
        let left = ex(fma(-next, y, x));
        if !(abs(left) < abs(r)) {
            break;
        }
        q = next;
        r = left;
    }
    return q;
}

// Where two edges are against each other: `touch::Across`.
struct Across {
    s: f32,
    t: f32,
    normal: vec3<f32>,
    height: f32,
    // Across: not side by side and the two closest points inside the edges.
    over: bool,
    // `r·(u × v) < 0`.
    back: bool,
    // Not side by side: `normal` and `height` mean something.
    wide: bool,
}

// `touch::across`.
fn across(u: vec3<f32>, v: vec3<f32>, r: vec3<f32>, exact: bool) -> Across {
    var out: Across;
    let n = cross_e(u, v, exact);
    let nn = dot_e(n, n, exact);
    let rn = dot_e(r, n, exact);
    out.back = rn < 0.0;
    out.s = 0.0;
    out.t = 0.0;
    out.normal = vec3<f32>(0.0);
    out.height = 0.0;
    out.over = false;
    out.wide = false;
    let sines = exm(EDGE_ACROSS * EDGE_ACROSS * dot_e(u, u, exact), exact);
    if !(nn > exm(sines * dot_e(v, v, exact), exact)) {
        return out;
    }
    let s = div_e(-dot_e(cross_e(r, v, exact), n, exact), nn, exact);
    let t = div_e(-dot_e(cross_e(r, u, exact), n, exact), nn, exact);
    let length = sqrt(nn);
    out.s = s;
    out.t = t;
    out.height = exm(rn / length, exact);
    out.normal = n / length;
    out.over = s > 0.0 && s < 1.0 && t > 0.0 && t < 1.0;
    out.wide = true;
    return out;
}

// The closest points of two edges: `s`, `t` and `P − Q`.
struct Closest {
    s: f32,
    t: f32,
    away: vec3<f32>,
}

// `touch::closest_on_edges` (Ericson 2005, §5.1.9): the closest point of the first line to
// the second, clamped to the edge; the closest point of the second edge to that; and, where
// this one had to be clamped too, the closest point of the first edge to it.
fn closest_on_edges(u: vec3<f32>, v: vec3<f32>, r: vec3<f32>, exact: bool) -> Closest {
    let a = dot_e(u, u, exact);
    let e = dot_e(v, v, exact);
    let f = dot_e(v, r, exact);
    let c = dot_e(u, r, exact);
    let b = dot_e(u, v, exact);
    let denominator = exm(exm(a * e, exact) - exm(b * b, exact), exact);
    var s = 0.0;
    if denominator > 0.0 {
        let numerator = exm(exm(b * f, exact) - exm(c * e, exact), exact);
        s = clamp(div_e(numerator, denominator, exact), 0.0, 1.0);
    }
    var t = div_e(exm(exm(b * s, exact) + f, exact), e, exact);
    if t < 0.0 {
        t = 0.0;
        s = clamp(div_e(-c, a, exact), 0.0, 1.0);
    } else if t > 1.0 {
        t = 1.0;
        s = clamp(div_e(exm(b - c, exact), a, exact), 0.0, 1.0);
    }
    let on_first = exm3(r + exm3(u * s, exact), exact);
    return Closest(s, t, exm3(on_first - exm3(v * t, exact), exact));
}

// The bucket of a cell in its section of the table (`cells.wgsl`).
fn bucket_of(cell: vec3<i32>) -> u32 {
    let c = bitcast<vec3<u32>>(cell);
    return (c.x + ((c.y * 19349663u) ^ (c.z * 83492791u))) & touch.mask;
}

// The cells of the table are this many times smaller than `touch.edge_cell`, the farthest anything
// near can be (`touch_items.wgsl`). Smaller cells fit closer round what is near and are more to look
// up, but the cells of a row along x are side by side in the table (`cells.wgsl`) and are looked
// up at once. Of 1, 2 and 3 the lists are made fastest with 2. An edge pulled past the slack of the cells
// may be out of them: they reach less far than whole ones, and at two and a half times its length the
// cloth keeps 98.0 in a hundred of its pairs and not 98.6 (`tests/gpu_near.rs`).
const CELL_SPLIT: i32 = 2;
const ROW: i32 = 2 * CELL_SPLIT + 1;
const ROWS: i32 = ROW * ROW;
// A row that goes past the end of the section starts again from its beginning: two stretches.
const STRETCHES: u32 = 2u * u32(ROWS);
// Candidates kept before any is looked at.
const KEPT: u32 = 64u;

// The cells of a row that may hold something within `far` of `p`: the buckets of a run, the last
// included, in the section. `last < first` for none, `last` past the section for a run that
// starts again.
fn run_of(row: i32, home: vec3<i32>, side: f32, p: vec3<f32>, far: f32) -> vec2<u32> {
    let cell = home + vec3<i32>(0, row % ROW - CELL_SPLIT, row / ROW - CELL_SPLIT);
    let low = vec3<f32>(cell).yz * side;
    let gap = max(max(low - p.yz, p.yz - (low + vec2<f32>(side))), vec2<f32>(0.0));
    let left = CULL_SLACK * far * far - dot(gap, gap);
    if !(left >= 0.0) {
        return vec2<u32>(1u, 0u);
    }
    let along = sqrt(left);
    let from_x = max(i32(floor((p.x - along) / side)), home.x - CELL_SPLIT);
    let to_x = min(i32(floor((p.x + along) / side)), home.x + CELL_SPLIT);
    let more = u32(max(to_x - from_x, 0));
    if more >= touch.mask {
        return vec2<u32>(0u, touch.mask);
    }
    let first = bucket_of(vec3<i32>(from_x, cell.yz));
    return vec2<u32>(first, first + more);
}

// (distance, index), compared exactly: whether edge `f` at `d2` comes before `entry` at
// `other`.
fn before(d2: f32, f: u32, other: f32, entry: u32) -> bool {
    return d2 < other || (d2 == other && f < (entry & ~FLAGS));
}

// `gpu::solver::WORKGROUP_SIZE`.
@compute @workgroup_size(64)
fn near_edges_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let e = id.x;
    if e >= touch.edges {
        return;
    }
    let base = e * SLOTS;
    // The row of before, for the sides that are kept.
    var old: array<u32, 16>;
    for (var k = 0u; k < SLOTS; k++) {
        old[k] = edge_near[base + k];
    }
    // The nearest so far, ordered.
    var best_d: array<f32, 16>;
    var best_e: array<u32, 16>;
    var found = 0u;
    let item = items[touch.triangles + e];
    // An edge of no length is in no bucket and has an empty row.
    if item.w >= 0 {
        let slots = min(touch.slots, SLOTS);
        let reach2 = exm(touch.reach * touch.reach, EXACT);
        let keep = TOUCH_KEEP * touch.thickness;
        let keep2 = exm(keep * keep, EXACT);
        let ends = edge_ends[e];
        let pa = pos[ends.x];
        let pb = pos[ends.y];
        let held = pa.w <= 0.0 && pb.w <= 0.0;
        let u = exm3(pb.xyz - pa.xyz, EXACT);
        let middle = exm3(pa.xyz + exm3(u * 0.5, EXACT), EXACT);
        let half = 0.5 * sqrt(dot_e(u, u, EXACT));
        let home = item.xyz;
        // No edge is longer than the cells allow: twice `edge_cell − reach`, less the slack
        // that lets it stretch.
        let farthest = touch.reach + half + 0.5 * (touch.edge_cell - touch.reach);
        let side = touch.edge_cell / f32(CELL_SPLIT);
        // The section of the edges, the second.
        let section = touch.mask + 1u;
        // The stretches of `balls` and `cell_items` to walk.
        var stretch_at: array<u32, STRETCHES>;
        var stretch_end: array<u32, STRETCHES>;
        var stretches = 0u;
        for (var row = 0; row < ROWS; row++) {
            let run = run_of(row, home, side, middle, farthest);
            var first = run.x;
            var last = min(run.y, touch.mask);
            for (var part = 0; part < 2 && first <= last; part++) {
                let begin = cells[section + first - 1u];
                let end = cells[section + last];
                if begin < end {
                    stretch_at[stretches] = begin;
                    stretch_end[stretches] = end;
                    stretches++;
                }
                if run.y <= touch.mask {
                    break;
                }
                first = 0u;
                last = run.y - touch.mask - 1u;
            }
        }
        // Two loops in turn, and not one in the other for every candidate: the first walks
        // the stretches and keeps what is not turned away at one load, the second looks at
        // those. The invocations of a workgroup go in step, and one that has nothing to do
        // waits for the others: nested, every one of them waited at every cell for the
        // fullest and at every candidate for any that kept its own. The row is of the
        // nearest, whatever the order they come in.
        var kept: array<u32, KEPT>;
        var stretch = 0u;
        var k = stretch_at[0];
        while stretch < stretches {
            var count = 0u;
            while stretch < stretches && count < KEPT {
                // Two edges are no closer than their middles less half of each: most of
                // what a cell holds goes here, at one load.
                let other_middle = balls[k];
                let between = exm3(other_middle.xyz - middle, EXACT);
                let far = exm(exm(touch.reach + half, EXACT) + other_middle.w, EXACT);
                if dot_e(between, between, EXACT) < exm(far * far, EXACT) {
                    let other = cell_items[k];
                    // A pair is in the row of its lower edge.
                    if other > touch.triangles + e {
                        kept[count] = other;
                        count++;
                    }
                }
                k++;
                if k >= stretch_end[stretch] {
                    stretch++;
                    if stretch < stretches {
                        k = stretch_at[stretch];
                    }
                }
            }
            for (var c = 0u; c < count; c++) {
                let other = kept[c];
                let f = other - touch.triangles;
                let far_ends = edge_ends[f];
                let pc = pos[far_ends.x];
                let pd = pos[far_ends.y];
                let v = exm3(pd.xyz - pc.xyz, EXACT);
                if held && pc.w <= 0.0 && pd.w <= 0.0 {
                    continue;
                }
                // AC-D4 on the edges: never an end of one welded to an end of the other.
                if far_ends.z == ends.z || far_ends.w == ends.z
                    || far_ends.z == ends.w || far_ends.w == ends.w {
                    continue;
                }
                let r = exm3(pa.xyz - pc.xyz, EXACT);
                let closest = closest_on_edges(u, v, r, EXACT);
                let d2 = dot_e(closest.away, closest.away, EXACT);
                if !(d2 < reach2) {
                    continue;
                }
                // Two rows may share buckets, and then what is in them comes twice: once is
                // enough. (One that was here and was put out by nearer ones is put out again.)
                var twice = false;
                for (var j = 0u; j < found; j++) {
                    twice = twice || (best_e[j] & ~FLAGS) == f;
                }
                if twice {
                    continue;
                }
                if found == slots {
                    if slots == 0u || !before(d2, f, best_d[slots - 1u], best_e[slots - 1u]) {
                        continue;
                    }
                } else {
                    found++;
                }
                // Across, or close and not side by side, the side is the one remembered;
                // else the one of now.
                let now = across(u, v, r, EXACT);
                var back = now.back;
                if now.over || (now.wide && d2 < keep2) {
                    for (var j = 0u; j < SLOTS; j++) {
                        if old[j] != NONE && (old[j] & ~FLAGS) == f {
                            back = (old[j] & BACK) != 0u;
                            break;
                        }
                    }
                }
                var entry = f;
                if back {
                    entry = f | BACK;
                }
                var at = found - 1u;
                while at > 0u && before(d2, f, best_d[at - 1u], best_e[at - 1u]) {
                    best_d[at] = best_d[at - 1u];
                    best_e[at] = best_e[at - 1u];
                    at--;
                }
                best_d[at] = d2;
                best_e[at] = entry;
            }
        }
    }
    for (var k = 0u; k < SLOTS; k++) {
        if k < found {
            edge_near[base + k] = best_e[k];
        } else {
            edge_near[base + k] = NONE;
        }
    }
}

// A vector in fixed point: `touch::push_of`.
fn fixed(v: vec3<f32>) -> vec3<i32> {
    return vec3<i32>(round(clamp(
        v * PUSH_PER_MM,
        vec3<f32>(-PUSH_MOST),
        vec3<f32>(PUSH_MOST),
    )));
}

// What a contact counts for in the mean of a vertex: `touch::deep_weight`. The deeper it
// is past half of the thickness, the more, so that the light contacts beside it do not
// water it down while something pulls one layer through the other.
fn deep_weight(depth: f32) -> f32 {
    let past = (depth / touch.thickness - DEEP) / (1.0 - DEEP);
    return 1.0 + (DEEP_WEIGHT - 1.0) * clamp(past, 0.0, 1.0);
}

// How much of a repair of `depth` stops no approach, when the two sides came `approach`
// closer in this substep: `touch::spare`.
fn spare_of(depth: f32, approach: f32) -> f32 {
    return depth - clamp(approach, 0.0, depth);
}

// The sum of the weights of the contacts vertex `i` had in the last pass, which its mass is
// split by (`touch::parts_of`): word 7, written by `apply_touch.wgsl` alone.
fn load_of(i: u32) -> f32 {
    return f32(atomicLoad(&push[8u * i + 7u])) / PUSH_PER_MM;
}

// Of a correction already weighted, the part that is no speed.
fn scatter_spare(i: u32, spare: vec3<f32>) {
    let q = fixed(spare);
    atomicAdd(&push[8u * i + 4u], q.x);
    atomicAdd(&push[8u * i + 5u], q.y);
    atomicAdd(&push[8u * i + 6u], q.z);
}

// One more correction for vertex `i`, the part of it that is no speed, and its weight.
fn scatter(i: u32, correction: vec3<f32>, spare: vec3<f32>, weight: f32) {
    let q = fixed(correction);
    atomicAdd(&push[8u * i], q.x);
    atomicAdd(&push[8u * i + 1u], q.y);
    atomicAdd(&push[8u * i + 2u], q.z);
    atomicAdd(&push[8u * i + 3u], i32(round(weight * PUSH_PER_MM)));
    scatter_spare(i, spare);
}

// `gpu::solver::WORKGROUP_SIZE`.
@compute @workgroup_size(64)
fn touch_edges_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let e = id.x;
    if e >= touch.edges {
        return;
    }
    let base = e * SLOTS;
    let ends = edge_ends[e];
    let pa = pos[ends.x];
    let pb = pos[ends.y];
    let u = pb.xyz - pa.xyz;
    for (var slot = 0u; slot < SLOTS; slot++) {
        let entry = edge_near[base + slot];
        if entry == NONE {
            break;
        }
        let f = entry & ~FLAGS;
        let far_ends = edge_ends[f];
        let pc = pos[far_ends.x];
        let pd = pos[far_ends.y];
        let v = pd.xyz - pc.xyz;
        let r = pa.xyz - pc.xyz;
        let now = across(u, v, r, false);
        // Where the two meet, along which way the first is pushed and how deep.
        var s = now.s;
        var t = now.t;
        var direction = vec3<f32>(0.0);
        var depth = 0.0;
        if now.over {
            // Across: the side is kept, along the common normal.
            var side = 1.0;
            if (entry & BACK) != 0u {
                side = -1.0;
            }
            direction = now.normal * side;
            depth = touch.thickness - side * now.height;
        } else {
            if !now.wide {
                // Side by side: no contact of edge on edge, and the side follows.
                if now.back {
                    edge_near[base + slot] = f | BACK;
                } else {
                    edge_near[base + slot] = f;
                }
                continue;
            }
            // Past an end: the two segments. The side is kept from close, else follows.
            let closest = closest_on_edges(u, v, r, false);
            let distance = length(closest.away);
            var back = now.back;
            if distance < TOUCH_KEEP * touch.thickness {
                back = (entry & BACK) != 0u;
            }
            if back {
                edge_near[base + slot] = f | BACK;
            } else {
                edge_near[base + slot] = f;
            }
            var side = 1.0;
            if back {
                side = -1.0;
            }
            let height = side * now.height;
            s = closest.s;
            t = closest.t;
            // Gone through past an end, or the two touch: the distance has no side, the
            // normal has.
            if height < 0.0 || distance <= LENGTH_FLOOR_MM {
                direction = now.normal * side;
                depth = touch.thickness - height;
            } else {
                direction = closest.away / distance;
                depth = touch.thickness - distance;
            }
        }
        if !(depth > 0.0) {
            continue;
        }
        // The gradients of the constraint on `a`, `b`, `c`, `d`, times `direction`; what `P`
        // moved against `Q` is the same sum of the displacements.
        let ga = 1.0 - s;
        let gb = s;
        let gc = t - 1.0;
        let gd = -t;
        let moved = disp[ends.x].xyz * ga
            + disp[ends.y].xyz * gb
            + disp[far_ends.x].xyz * gc
            + disp[far_ends.y].xyz * gd;
        let parting = dot(moved, direction);
        let along = moved - direction * parting;
        let taken = min(touch.friction * depth / max(length(along), LENGTH_FLOOR_MM), 1.0);
        let whole = direction * depth - along * taken;
        let weight = deep_weight(depth);
        // How many parts like that of this contact the mass of each vertex is split into.
        let split = max(vec4<f32>(load_of(ends.x), load_of(ends.y), load_of(far_ends.x), load_of(far_ends.y)), vec4<f32>(weight)) / weight;
        let denominator = max(
            ga * ga * pa.w * split.x + gb * gb * pb.w * split.y + gc * gc * pc.w * split.z + gd * gd * pd.w * split.w,
            DENOMINATOR_FLOOR,
        );
        let spare = direction * spare_of(depth, -parting);
        let shares = vec4<f32>(ga * pa.w, gb * pb.w, gc * pc.w, gd * pd.w) / denominator;
        scatter(ends.x, whole * shares.x, spare * shares.x, weight);
        scatter(ends.y, whole * shares.y, spare * shares.y, weight);
        scatter(far_ends.x, whole * shares.z, spare * shares.z, weight);
        scatter(far_ends.y, whole * shares.w, spare * shares.w, weight);
    }
}
