// Cloth against cloth, a vertex against the triangles near it (AC-T05, AC-T06; AC-D1 … AC-D7,
// AC-D12, AC-D16). Two entry points that share the closest point of a triangle:
//
// - `near_main`, at a refresh of the lists: the row of every vertex is made again from the
//   hash table of `cells.wgsl`. The reference is `mou_sim::touch::refresh_tuned`.
// - `touch_main`, in every substep between the tapes and the skin: the contacts of every
//   vertex with the triangles of its row. The reference is `mou_sim::touch::touch_vertex`
//   with `TouchTuning::GPU`: the reaction on the triangle (variant V2), no static friction.
//
// The contact. For a point `p` and a triangle `a b c`, `q` is the closest point of the
// triangle (Ericson 2005, "Real-time collision detection", §5.1.5), `β` its barycentric
// coordinates, `n` the unit normal. On its side the point stays one thickness `h` away,
// `C = |p − q| − h ≥ 0`, pushed along `(p − q)/|p − q|`; gone through, `C = s·(p − a)·n − h`,
// pushed along `s·n`, with `s = ±1` the side remembered in bit 31 of the entry. One XPBD
// iteration with no compliance: the point moves by `w_p / (w_p + Σ βᵢ²·wᵢ)` of the depth and
// corner `i` by `−βᵢ·wᵢ` over the same. Coulomb friction on positions (Macklin et al. 2014,
// "Unified particle physics", eq. 24) on what the point moved against the contact point in
// the substep. The correction of a vertex is the mean of those of its contacts and of what
// the other contacts gave it (constraint averaging, Macklin et al. 2014, §4.2), weighted
// by how deep they are (`deep_weight`). Of every correction the part that stops no approach
// of the two sides (`spare_of`) is summed apart too: it is no speed (`settle_main`).
//
// What a vertex gathers from its own row goes to `delta` (the sum in `xyz`, the weights in
// `w`), in `f32`, in the order of the row. What it gives the corners of the triangles is a
// scatter: every correction is rounded to 1/65 536 mm and added to `push` with `atomicAdd`
// (eight `i32` per vertex: the sum, the weights, the sum of the parts that are no speed and
// a word unused), so the sum does not depend on the order of the invocations and is the
// same bytes at every run (AC-D7; `touch::push_of`).
// `apply_touch.wgsl` takes the mean and moves the vertices.
//
// One invocation per vertex, which writes only its own row and its own `delta`.
// `near_main` binds eight storage buffers, `touch_main` six (`TOUCH_PASSES`).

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
@group(0) @binding(2) var<storage, read> indices: array<u32>;
// 16 entries per vertex: a triangle, bit 31 the side; all ones after the last.
@group(0) @binding(3) var<storage, read_write> near: array<u32>;
// `touch_main` only.
@group(0) @binding(4) var<storage, read> disp: array<vec4<f32>>;
@group(0) @binding(5) var<storage, read_write> delta: array<vec4<f32>>;
@group(0) @binding(6) var<storage, read_write> push: array<atomic<i32>>;
// `near_main` only. Word `b` of `cells` is the end of bucket `b` (`cells_fill`).
@group(0) @binding(7) var<storage, read> cells: array<u32>;
@group(0) @binding(8) var<storage, read> cell_items: array<u32>;
// The balls round the items in the order of `cell_items` (`touch_sorted.wgsl`).
@group(0) @binding(9) var<storage, read> balls: array<vec4<f32>>;
// Row of vertex v: the triangles it never touches, increasing.
@group(0) @binding(10) var<storage, read> skip_offsets: array<u32>;
@group(0) @binding(11) var<storage, read> skip_entries: array<u32>;

// `touch::TOUCH_SLOTS`, `TOUCH_NONE`, `TOUCH_BACK`.
const SLOTS: u32 = 16u;
const NONE: u32 = 0xffffffffu;
const BACK: u32 = 0x80000000u;
// `touch::TOUCH_FLAT`, `TOUCH_KEEP`.
const TOUCH_FLAT: f32 = 1e-3;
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
// Past this a coordinate or a height is not a number of a garment.
const NOT_A_NUMBER: f32 = 1e30;
// What the quick test of `near_main` leaves between itself and the reach, on the square of
// a distance: a hundredth, a thousand times what the rounding of a backend moves it by.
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
// same triangles in another order. Mixing in a number it cannot know (0, from the uniform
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

// Where a point is against a triangle: `touch::Foot`.
struct Foot {
    bary: vec3<f32>,
    // From the closest point to the point.
    away: vec3<f32>,
    normal: vec3<f32>,
    // Height of the point over the plane of the triangle.
    height: f32,
    // The closest point is inside the triangle.
    over: bool,
    // Not a flat triangle.
    ok: bool,
}

// `touch::foot`: the closest point of the triangle with edges `ab`, `ac` to the point at
// `ap` from `a`. Seven regions told apart by the signs of six dot products and of the three
// areas they give; everything on differences from `a`.
fn foot(ab: vec3<f32>, ac: vec3<f32>, ap: vec3<f32>, exact: bool) -> Foot {
    var out: Foot;
    out.ok = false;
    let n = cross_e(ab, ac, exact);
    let area2 = dot_e(n, n, exact);
    let bc = exm3(ac - ab, exact);
    let longest = max(max(dot_e(ab, ab, exact), dot_e(ac, ac, exact)), dot_e(bc, bc, exact));
    if !(area2 > exm(exm(TOUCH_FLAT * TOUCH_FLAT * longest, exact) * longest, exact)) {
        return out;
    }
    let d1 = dot_e(ab, ap, exact);
    let d2 = dot_e(ac, ap, exact);
    let bp = exm3(ap - ab, exact);
    let d3 = dot_e(ab, bp, exact);
    let d4 = dot_e(ac, bp, exact);
    let cp = exm3(ap - ac, exact);
    let d5 = dot_e(ab, cp, exact);
    let d6 = dot_e(ac, cp, exact);
    let vc = exm(exm(d1 * d4, exact) - exm(d3 * d2, exact), exact);
    let vb = exm(exm(d5 * d2, exact) - exm(d1 * d6, exact), exact);
    let va = exm(exm(d3 * d6, exact) - exm(d5 * d4, exact), exact);
    // The closest point is `a + v·ab + w·ac`.
    var v = 0.0;
    var w = 0.0;
    var over = false;
    if d1 <= 0.0 && d2 <= 0.0 {
        // The corner `a`.
    } else if d3 >= 0.0 && d4 <= d3 {
        v = 1.0;
    } else if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        v = div_e(d1, exm(d1 - d3, exact), exact);
    } else if d6 >= 0.0 && d5 <= d6 {
        w = 1.0;
    } else if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        w = div_e(d2, exm(d2 - d6, exact), exact);
    } else if va <= 0.0 && d4 >= d3 && d5 >= d6 {
        let along = exm(d4 - d3, exact);
        w = div_e(along, exm(along + exm(d5 - d6, exact), exact), exact);
        v = exm(1.0 - w, exact);
    } else {
        let scale = div_e(1.0, exm(exm(va + vb, exact) + vc, exact), exact);
        v = exm(vb * scale, exact);
        w = exm(vc * scale, exact);
        over = true;
    }
    out.away = exm3(ap - exm3(exm3(ab * v, exact) + exm3(ac * w, exact), exact), exact);
    let length = sqrt(area2);
    out.height = div_e(dot_e(ap, n, exact), length, exact);
    // What is not a number is no contact (`is_finite` on the CPU), told by comparisons a
    // compiler cannot drop.
    if !(abs(v) < NOT_A_NUMBER && abs(w) < NOT_A_NUMBER && abs(out.height) < NOT_A_NUMBER) {
        return out;
    }
    out.bary = vec3<f32>(exm(exm(1.0 - v, exact) - w, exact), v, w);
    out.normal = n / length;
    out.over = over;
    out.ok = true;
    return out;
}

// The three corners of triangle `t`.
fn corners_of(t: u32) -> vec3<u32> {
    return vec3<u32>(indices[3u * t], indices[3u * t + 1u], indices[3u * t + 2u]);
}

// `touch::cell_of`.
fn cell_of(p: vec3<f32>, side: f32) -> vec3<i32> {
    return vec3<i32>(floor(p / side));
}

// The bucket of a cell in the section of the triangles, the first (`cells.wgsl`).
fn bucket_of(cell: vec3<i32>) -> u32 {
    let c = bitcast<vec3<u32>>(cell);
    return (c.x + ((c.y * 19349663u) ^ (c.z * 83492791u))) & touch.mask;
}

// The cells of the triangles are as large as the farthest anything near can be, and the cells of a row
// along x are side by side in the table (`cells.wgsl`): the 27 round a vertex are nine rows, each
// looked up at once. Halves, as for the edges, gain nothing here and lose more of the pairs of cloth
// pulled past the slack of the cells (`tests/gpu_near.rs`).
const ROW: i32 = 3;
const ROWS: i32 = ROW * ROW;
// A row that goes past the end of the section starts again from its beginning: two stretches.
const STRETCHES: u32 = 2u * u32(ROWS);
// Candidates kept before any is looked at.
const KEPT: u32 = 64u;

// The cells of a row that may hold something within `far` of `p`: the buckets of a run, the last
// included, in the section. `last < first` for none, `last` past the section for a run that
// starts again.
fn run_of(row: i32, home: vec3<i32>, side: f32, p: vec3<f32>, far: f32) -> vec2<u32> {
    let cell = home + vec3<i32>(0, row % ROW - 1, row / ROW - 1);
    let low = vec3<f32>(cell).yz * side;
    let gap = max(max(low - p.yz, p.yz - (low + vec2<f32>(side))), vec2<f32>(0.0));
    let left = CULL_SLACK * far * far - dot(gap, gap);
    if !(left >= 0.0) {
        return vec2<u32>(1u, 0u);
    }
    let along = sqrt(left);
    let from_x = max(i32(floor((p.x - along) / side)), home.x - 1);
    let to_x = min(i32(floor((p.x + along) / side)), home.x + 1);
    let more = u32(max(to_x - from_x, 0));
    if more >= touch.mask {
        return vec2<u32>(0u, touch.mask);
    }
    let first = bucket_of(vec3<i32>(from_x, cell.yz));
    return vec2<u32>(first, first + more);
}

// Whether triangle `t` is in the row `[begin, end)` of the exclusions: a binary search.
fn skipped(t: u32, begin: u32, end: u32) -> bool {
    var lo = begin;
    var hi = end;
    while lo < hi {
        let mid = lo + (hi - lo) / 2u;
        let entry = skip_entries[mid];
        if entry == t {
            return true;
        }
        if entry < t {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return false;
}

// (distance, index), compared exactly: whether triangle `t` at `d2` comes before `entry`
// at `other`.
fn before(d2: f32, t: u32, other: f32, entry: u32) -> bool {
    return d2 < other || (d2 == other && t < (entry & ~BACK));
}

// `gpu::solver::WORKGROUP_SIZE`.
@compute @workgroup_size(64)
fn near_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let v = id.x;
    if v >= arrayLength(&pos) {
        return;
    }
    let base = v * SLOTS;
    // The row of before, for the sides that are kept.
    var old: array<u32, 16>;
    for (var k = 0u; k < SLOTS; k++) {
        old[k] = near[base + k];
    }
    // The nearest so far, ordered.
    var best_d: array<f32, 16>;
    var best_e: array<u32, 16>;
    var found = 0u;
    let p = pos[v];
    // A pinned vertex has an empty row.
    if p.w > 0.0 {
        let slots = min(touch.slots, SLOTS);
        let reach2 = exm(touch.reach * touch.reach, EXACT);
        let keep = TOUCH_KEEP * touch.thickness;
        let keep2 = exm(keep * keep, EXACT);
        let skip_begin = skip_offsets[v];
        let skip_end = skip_offsets[v + 1u];
        let home = cell_of(p.xyz, touch.cell);
        // The stretches of `balls` and `cell_items` to walk.
        var stretch_at: array<u32, STRETCHES>;
        var stretch_end: array<u32, STRETCHES>;
        var stretches = 0u;
        for (var row = 0; row < ROWS; row++) {
            let run = run_of(row, home, touch.cell, p.xyz, touch.cell);
            var first = run.x;
            var last = min(run.y, touch.mask);
            for (var part = 0; part < 2 && first <= last; part++) {
                var begin = 0u;
                if first > 0u {
                    begin = cells[first - 1u];
                }
                let end = cells[last];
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
        // Two loops in turn, as in `touch_edges.wgsl`: what is not turned away at one load, then
        // a look at it.
        var kept: array<u32, KEPT>;
        var stretch = 0u;
        var k = stretch_at[0];
        while stretch < stretches {
            var count = 0u;
            while stretch < stretches && count < KEPT {
                // Most of what the cells hold is out of reach: a triangle is inside the
                // ball round its centroid through its farthest corner, so a vertex farther
                // from the centroid than the reach and that radius is farther from the
                // triangle than the reach. With `CULL_SLACK` to spare the test needs no
                // care in its rounding, and leaves out nothing the oracle keeps.
                let ball = balls[k];
                let gp = p.xyz - ball.xyz;
                let far = touch.reach + ball.w;
                if !(dot(gp, gp) > CULL_SLACK * far * far) {
                    kept[count] = cell_items[k];
                    count++;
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
                let t = kept[c];
                if skipped(t, skip_begin, skip_end) {
                    continue;
                }
                let corners = corners_of(t);
                let a = pos[corners.x].xyz;
                let b = pos[corners.y].xyz;
                let d = pos[corners.z].xyz;
                let f = foot(exm3(b - a, EXACT), exm3(d - a, EXACT), exm3(p.xyz - a, EXACT), EXACT);
                if !f.ok {
                    continue;
                }
                let d2 = dot_e(f.away, f.away, EXACT);
                if !(d2 < reach2) {
                    continue;
                }
                // Two of the rows looked in may share buckets, and then their triangles
                // come twice: once is enough. (One that was here and was put out by nearer
                // ones is put out again.)
                var twice = false;
                for (var j = 0u; j < found; j++) {
                    twice = twice || (best_e[j] & ~BACK) == t;
                }
                if twice {
                    continue;
                }
                if found == slots {
                    if slots == 0u || !before(d2, t, best_d[slots - 1u], best_e[slots - 1u]) {
                        continue;
                    }
                } else {
                    found++;
                }
                // Over the triangle, or close to its border, the side is the one
                // remembered; beside it, the one the vertex is on.
                var back = f.height < 0.0;
                if f.over || d2 < keep2 {
                    for (var j = 0u; j < SLOTS; j++) {
                        if old[j] != NONE && (old[j] & ~BACK) == t {
                            back = (old[j] & BACK) != 0u;
                            break;
                        }
                    }
                }
                var entry = t;
                if back {
                    entry = t | BACK;
                }
                var at = found - 1u;
                while at > 0u && before(d2, t, best_d[at - 1u], best_e[at - 1u]) {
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
            near[base + k] = best_e[k];
        } else {
            near[base + k] = NONE;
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
fn touch_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let v = id.x;
    if v >= arrayLength(&pos) {
        return;
    }
    let p = pos[v];
    if !(p.w > 0.0) {
        delta[v] = vec4<f32>(0.0);
        return;
    }
    let base = v * SLOTS;
    let keep = TOUCH_KEEP * touch.thickness;
    let moved_v = disp[v].xyz;
    // The contacts that push on the side they should be, and those gone through: the sum
    // of the corrections and their number.
    var on_side = vec4<f32>(0.0);
    var gone_through = vec4<f32>(0.0);
    // The row with the sides of now, written only if nothing went through.
    var fresh: array<u32, 16>;
    // The contacts of the row, for the reactions.
    var press_corners: array<vec3<u32>, 16>;
    var press_shares: array<vec3<f32>, 16>;
    var press_whole: array<vec3<f32>, 16>;
    var press_spare: array<vec3<f32>, 16>;
    var press_own: array<f32, 16>;
    var press_weight: array<f32, 16>;
    var press_through: array<bool, 16>;
    var count = 0u;
    var filled = 0u;
    for (var slot = 0u; slot < SLOTS; slot++) {
        let entry = near[base + slot];
        if entry == NONE {
            break;
        }
        filled = slot + 1u;
        fresh[slot] = entry;
        let corners = corners_of(entry & ~BACK);
        let pa = pos[corners.x];
        let pb = pos[corners.y];
        let pc = pos[corners.z];
        let f = foot(pb.xyz - pa.xyz, pc.xyz - pa.xyz, p.xyz - pa.xyz, false);
        if !f.ok {
            continue;
        }
        let distance = length(f.away);
        var back = (entry & BACK) != 0u;
        if !(f.over || distance < keep) {
            // Beside the triangle and clear of its border: the side follows.
            back = f.height < 0.0;
            if back {
                fresh[slot] = entry | BACK;
            } else {
                fresh[slot] = entry & ~BACK;
            }
        }
        var side = 1.0;
        if back {
            side = -1.0;
        }
        let height = side * f.height;
        let through = height < 0.0;
        // Along which way the point is pushed, and how far it is along it.
        var direction = f.normal * side;
        var gap = height;
        if !(through || f.over || distance <= LENGTH_FLOOR_MM) {
            direction = f.away / distance;
            gap = distance;
        }
        let depth = touch.thickness - gap;
        if !(depth > 0.0) {
            continue;
        }
        // Coulomb: of what the point moved across the contact in this substep, against
        // the point of the triangle it touches, at most `μ·depth` is taken away.
        let moved = moved_v
            - (disp[corners.x].xyz * f.bary.x
                + disp[corners.y].xyz * f.bary.y
                + disp[corners.z].xyz * f.bary.z);
        let parting = dot(moved, direction);
        let along = moved - direction * parting;
        let taken = min(touch.friction * depth / max(length(along), LENGTH_FLOOR_MM), 1.0);
        let whole = direction * depth - along * taken;
        let weights = vec3<f32>(pa.w, pb.w, pc.w);
        let weight = deep_weight(depth);
        // How many parts like that of this contact the mass of each vertex is split into.
        let split = max(vec4<f32>(load_of(v), load_of(corners.x), load_of(corners.y), load_of(corners.z)), vec4<f32>(weight)) / weight;
        let denominator = max(
            p.w * split.x
                + f.bary.x * f.bary.x * weights.x * split.y
                + f.bary.y * f.bary.y * weights.y * split.z
                + f.bary.z * f.bary.z * weights.z * split.w,
            DENOMINATOR_FLOOR,
        );
        let own = p.w / denominator;
        let correction = vec4<f32>(whole * own, weight);
        if through {
            gone_through += correction;
        } else {
            on_side += correction;
        }
        press_corners[count] = corners;
        press_shares[count] = -f.bary * weights / denominator;
        press_whole[count] = whole;
        press_spare[count] = direction * spare_of(depth, -parting);
        press_own[count] = own;
        press_weight[count] = weight;
        press_through[count] = through;
        count++;
    }
    // Gone through something: back first, and no side is taken again meanwhile.
    let through = gone_through.w > 0.0;
    if !through {
        for (var slot = 0u; slot < filled; slot++) {
            near[base + slot] = fresh[slot];
        }
    }
    // The reactions: the corners of the triangles of the contacts that count.
    for (var k = 0u; k < count; k++) {
        if press_through[k] == through {
            let corners = press_corners[k];
            let shares = press_shares[k];
            let whole = press_whole[k];
            let spare = press_spare[k];
            let weight = press_weight[k];
            scatter(corners.x, whole * shares.x, spare * shares.x, weight);
            scatter(corners.y, whole * shares.y, spare * shares.y, weight);
            scatter(corners.z, whole * shares.z, spare * shares.z, weight);
            scatter_spare(v, spare * press_own[k]);
        }
    }
    if through {
        delta[v] = gone_through;
    } else {
        delta[v] = on_side;
    }
}
