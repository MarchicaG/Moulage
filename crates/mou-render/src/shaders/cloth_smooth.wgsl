// The garment drawn rounder than its triangles (D204): appended to cloth.wgsl and skin.wgsl by
// `cloth.rs`, and by `buttons.rs` for what lies on it (`smooth_on`).
//
// The lattice of the simulation is 15 mm wide. Drawn as it is, the outline of a fold is a chain
// of chords that go from one column of the lattice to the next, and in a chessboard lattice
// (D188) the nodes with eight neighbours stand off the cloth by some tenths of a millimetre on
// a bend and the others the other way: a line that should hang straight shows a ripple a few
// centimetres long. Both are of the lattice, not of the cloth, so both go here, where the
// garment is drawn; the solver never knows.
//
// 1. **The spline.** Round a node with all eight neighbours the garment is the quadratic box
//    spline of the four directions of the lattice, the threads and the two diagonals (Zwart 1973,
//    "Multivariate splines with nondegenerate partitions"; Powell 1974; de Boor,
//    Höllig, Riemenschneider 1993, "Box splines"): smooth, and with two properties no patch on
//    the triangles has. The fastest wave of the lattice, which changes sign at every step both
//    ways, is nothing everywhere on it: the ripple of the chessboard goes. And nodes that say the
//    same all along a thread or a diagonal, however they go across, give a surface that is
//    straight that way. (The transform of the spline is a product of four sinc, one per
//    direction; the one of that direction is zero at every alias of such a sheet.)
//
//    The second is what a tight fold on the bias asks for (`bias_fold.rs`). A chessboard lattice
//    folds that way only along the rows of its nodes with eight neighbours, 21 mm apart: a fold
//    of 15 mm of radius, as calico makes beside a side seam, is two of them. A patch on the
//    triangles takes what is between two nodes of a row from the side that crosses it, whose ends
//    are on the next rows, and the light swung by up to 50° at every node down the fold: a row of
//    ripples the solver never made. It depends on which diagonal cuts the square; the spline does
//    not know it.
//
// 2. **The border.** Where a vertex has not all its neighbours, a side of a triangle takes both
//    its points from the cell of the other end; if that has not either, from a cubic on the two
//    ends and their normals, and the inside from the patch on the three (Vlachos, Peters, Boyd,
//    Mitchell 2001, "Curved PN triangles"). A side with both ends on the border of its piece
//    stays straight: the other side of a seam has other normals, and the triangles that close the
//    seam join the two.
//
//    Every triangle is drawn as nine, on its corners, two points on each side and one inside. A
//    point on a side is computed from the two ends alone, so the two triangles on it get the same
//    to the bit and nothing opens between them.
//
// 3. **The skin through it** (D210). The solver keeps the nodes 2 mm off the skin, not what is
//    between them: over an edge of the body (the shoulder, the armpit, the heel) a triangle of
//    15 mm cuts up to 2 mm under. The body is drawn 6 mm further from the eye (M4-T25), which
//    hides that wherever the cloth is on the same ray, and not where the skin sticks out past
//    the outline of the garment. So a point nearer to the skin than `LIFT_MM` is drawn that far
//    from it, up the slope of the field the garment collides with. The points are 5 mm apart:
//    over an edge of 8 mm of radius the chord between two dips 5²/(8 · 8) = 0.4 mm, and the
//    field, linear between nodes 6 mm apart, says up to 6²/(8 · 8) = 0.6 mm too much there:
//    1 mm in all, and 1.5 with some to spare (`skin_pixels.rs`: 1 mm everywhere leaves 445
//    pixels of skin in 54 garments, 1.5 mm with 1 at the free edges none).
//    A point moves by where it is and by its own side, so nothing opens between two triangles.
//
// The place on the paper and the trim are those the flat triangle gives: only the points move,
// and their normals.

struct SmoothRest {
    uv: vec2<f32>,
    piece: u32,
    pad: u32,
}

// `ClothTrim` in cloth.rs.
struct SmoothTrim {
    close: vec4<f32>,
    along: vec4<f32>,
}

@group(2) @binding(0) var<storage, read> smooth_pos: array<vec4<f32>>;
@group(2) @binding(1) var<storage, read> smooth_normal: array<vec4<f32>>;
@group(2) @binding(2) var<storage, read> smooth_rest: array<SmoothRest>;
@group(2) @binding(3) var<storage, read> smooth_trim: array<SmoothTrim>;
@group(2) @binding(4) var<storage, read> smooth_indices: array<u32>;
// `ClothAround` in cloth.rs: the neighbours of each vertex on the lattice.
@group(2) @binding(5) var<storage, read> smooth_around: array<array<u32, 8>>;
// `ClothZipVertex` in zip.rs, bound only for a garment with a zip.
@group(2) @binding(6) var<storage, read> smooth_zip: array<vec4<f32>>;

// `CLOTH_AROUND_NONE` in cloth.rs.
const AROUND_NONE: u32 = 0xffffffffu;
// A normal leans from the plane across a side by this much at most (its sine): the chord of an
// arc of radius equal to the chord. Past that the cloth is creased, not round.
const LEAN_MOST: f32 = 0.5;
// A normal shorter than this is none, mm² (the cross product of two differences of 30 mm).
const NORMAL_LEAST: f32 = 1e-6;

// The nearest to the skin the garment is drawn, mm: `CLOTH_LIFT_MM` in cloth.rs; less at a free
// edge, which is seen beside the skin and should stay where it is, up to `LIFT_EDGE_WIDTH_MM`
// from it (a step of the lattice): `CLOTH_LIFT_EDGE_MM`.
const LIFT_MM: f32 = 1.5;
const LIFT_EDGE_MM: f32 = 1.0;
const LIFT_EDGE_WIDTH_MM: f32 = 15.0;
// The most a point is moved for it, mm: past that the cloth is not on the skin but lost in it.
const LIFT_MOST_MM: f32 = 6.0;
// A slope of the field shorter than this has no side (a crease between two walls), mm per mm.
const LIFT_SLOPE_LEAST: f32 = 0.1;

// `at`, no nearer to the skin than `lift`.
fn off_skin(at: vec3<f32>, lift: f32) -> vec3<f32> {
    let there = skin_at(at);
    let steep = length(there.xyz);
    if there.w >= lift || steep < LIFT_SLOPE_LEAST {
        return at;
    }
    return at + there.xyz * (min((lift - there.w) / steep, LIFT_MOST_MM) / steep);
}

// A vertex as the points near it are drawn from: one with all eight neighbours (`round`) from its
// cell of the spline, the others from the patches.
struct Corner {
    index: u32,
    border: bool,
    round: bool,
    at: vec3<f32>,
    normal: vec3<f32>,
    // The nearest to the skin it is drawn.
    lift: f32,
}

// The coefficient of the spline at `v`, from `base`: the position less an eighth of the second
// difference along the threads, so that a sheet bent to any quadratic is drawn where it is
// (a spline on the positions themselves would cut a fold of radius R short by h²/8R). A vertex
// without all its neighbours is its own.
fn coefficient(v: u32, base: vec3<f32>) -> vec3<f32> {
    let here = smooth_pos[v].xyz;
    let around = smooth_around[v];
    if around[0] == AROUND_NONE {
        return here - base;
    }
    let bend = (smooth_pos[around[0]].xyz - here) + (smooth_pos[around[1]].xyz - here)
        + (smooth_pos[around[2]].xyz - here) + (smooth_pos[around[3]].xyz - here);
    return (here - base) - 0.125 * bend;
}

struct Spot {
    at: vec3<f32>,
    normal: vec3<f32>,
}

// The spline in the cell of `v`, a vertex with all its neighbours, `off` steps from it along the
// weft and the warp, each at most half a step.
//
// The cell is cut by its two diagonals in four triangles, each a quadratic patch (Bézier). With
// `c` the coefficients, `o` that of `v`, `n` that of the neighbour the triangle looks to, `l` and
// `r` those to the left and the right of `v`, `nl` and `nr` those beside `n`, its six points are
//   at `v`                       o/2 + (the four along the threads)/8
//   at the corners of the cell   the mean of the four nodes round each
//   from `v` to a corner         o/2 + (n + l)/4 and o/2 + (n + r)/4
//   between the corners          (o + n)/2.
fn spline(v: u32, off: vec2<f32>) -> Spot {
    let around = smooth_around[v];
    let base = smooth_pos[v].xyz;
    let o = coefficient(v, base);
    let more = coefficient(around[0], base);
    let less = coefficient(around[1], base);
    let up = coefficient(around[2], base);
    let down = coefficient(around[3], base);
    // The axes of the triangle: `ahead` towards `n`, `side` towards `l`.
    let weft = abs(off.x) >= abs(off.y);
    let forward = select(off.y, off.x, weft) >= 0.0;
    var n: vec3<f32>;
    var l: vec3<f32>;
    var r: vec3<f32>;
    var nl: u32;
    var nr: u32;
    if weft {
        n = select(less, more, forward);
        l = up;
        r = down;
        nl = select(around[6], around[4], forward);
        nr = select(around[7], around[5], forward);
    } else {
        n = select(down, up, forward);
        l = more;
        r = less;
        nl = select(around[5], around[4], forward);
        nr = select(around[7], around[6], forward);
    }
    let middle = 0.5 * o + 0.125 * ((more + less) + (up + down));
    let left = 0.25 * ((o + n) + (l + coefficient(nl, base)));
    let right = 0.25 * ((o + n) + (r + coefficient(nr, base)));
    let to_left = 0.5 * o + 0.25 * (n + l);
    let to_right = 0.5 * o + 0.25 * (n + r);
    let between = 0.5 * (o + n);
    // The shares of the corners of the triangle.
    let ahead = abs(select(off.y, off.x, weft));
    let aside = clamp(select(off.x, off.y, weft), -ahead, ahead);
    let a = 1.0 - 2.0 * ahead;
    let b = ahead + aside;
    let c = ahead - aside;
    // Once along each side (de Casteljau), then the point and its two slopes.
    let p = middle * a + to_left * b + to_right * c;
    let q = to_left * a + left * b + between * c;
    let s = to_right * a + between * b + right * c;
    let slope_ahead = select(-1.0, 1.0, forward) * ((q + s) - 2.0 * p);
    let slope_aside = q - s;
    var out: Spot;
    out.at = base + (p * a + q * b + s * c);
    out.normal = select(
        cross(slope_aside, slope_ahead),
        cross(slope_ahead, slope_aside),
        weft,
    );
    // The paper of a mirrored piece turns the other way. Told at `v`, where the solver has the
    // normal: half a step away a tight fold may have turned it out of sight of that one.
    let turned = cross(more - less, up - down);
    if dot(turned, smooth_normal[v].xyz) < 0.0 {
        out.normal = -out.normal;
    }
    let size = length(out.normal);
    if size > NORMAL_LEAST {
        out.normal /= size;
    } else {
        out.normal = smooth_normal[v].xyz;
    }
    return out;
}

// Further than any neighbour, in steps.
const NOT_NEAR: f32 = 4.0;

// How many steps along the weft and the warp from `v` to its neighbour `to`, in the order of
// `ClothAround`; `NOT_NEAR` for a vertex that is none of the eight, or if `v` has not all eight.
fn steps_to(v: u32, to: u32) -> vec2<f32> {
    if to == v {
        return vec2<f32>(0.0);
    }
    let around = smooth_around[v];
    if around[0] != AROUND_NONE {
        if to == around[0] { return vec2<f32>(1.0, 0.0); }
        if to == around[1] { return vec2<f32>(-1.0, 0.0); }
        if to == around[2] { return vec2<f32>(0.0, 1.0); }
        if to == around[3] { return vec2<f32>(0.0, -1.0); }
        if to == around[4] { return vec2<f32>(1.0, 1.0); }
        if to == around[5] { return vec2<f32>(1.0, -1.0); }
        if to == around[6] { return vec2<f32>(-1.0, 1.0); }
        if to == around[7] { return vec2<f32>(-1.0, -1.0); }
    }
    return vec2<f32>(NOT_NEAR);
}

// How near to the skin `v` may be drawn.
fn lift_of(v: u32) -> f32 {
    // The hems and the other free edges.
    let close = smooth_trim[v].close.zw;
    let deep = (TRIM_REACH - max(close.x, close.y)) / LIFT_EDGE_WIDTH_MM;
    return mix(LIFT_EDGE_MM, LIFT_MM, clamp(deep, 0.0, 1.0));
}

fn corner(v: u32) -> Corner {
    var out: Corner;
    out.index = v;
    out.lift = lift_of(v);
    let around = smooth_around[v];
    out.round = around[0] != AROUND_NONE;
    if out.round {
        let spot = spline(v, vec2<f32>(0.0));
        out.at = spot.at;
        out.normal = spot.normal;
    } else {
        out.at = smooth_pos[v].xyz;
        out.normal = smooth_normal[v].xyz;
        out.border = around[1] != 0u;
    }
    return out;
}

// The control point of the side from `a` to `b` nearer to `a`: a third of the way, let down onto
// the plane of `a`.
fn control(a: Corner, b: Corner) -> vec3<f32> {
    let side = b.at - a.at;
    if a.border && b.border {
        return a.at + side / 3.0;
    }
    let most = LEAN_MOST * length(side);
    return a.at + (side - a.normal * clamp(dot(side, a.normal), -most, most)) / 3.0;
}

// The point of the side of `near` and `far`, a third of the way from `near`, off the skin. It is
// the point of the side whichever triangle asks: `near` and `far` are the same for both.
fn on_side(near: u32, far: u32) -> Spot {
    let third = 1.0 / 3.0;
    let lift = lift_of(near) * (1.0 - third) + lift_of(far) * third;
    var out: Spot;
    let step = steps_to(near, far);
    let back = steps_to(far, near);
    if step.x < NOT_NEAR {
        out = spline(near, step * third);
    } else if back.x < NOT_NEAR {
        // The cell of the other end, a sixth of a step past its border.
        out = spline(far, back * (1.0 - third));
    } else {
        let a = corner(near);
        let b = corner(far);
        let t = third;
        let s = 1.0 - t;
        out.at = a.at * (s * s * s) + control(a, b) * (3.0 * s * s * t)
            + control(b, a) * (3.0 * s * t * t) + b.at * (t * t * t);
        out.normal = a.normal * s + b.normal * t;
    }
    out.at = off_skin(out.at, lift);
    return out;
}

// How far from its vertex a cell is used, in steps: to its border, or two thirds of the way to a
// neighbour that has no cell of its own.
const CELL_MOST: f32 = 0.667;

// The point of the garment with `s` of each corner of the triangle `v`, none below 0, off the
// skin: from the cell of the corner it is in if that has all its neighbours, else from the patch of
// the three. On a side the one `on_side` gives, but for the last bits.
fn inside(v: vec3<u32>, s: vec3<f32>) -> Spot {
    let lift = lift_of(v.x) * s.x + lift_of(v.y) * s.y + lift_of(v.z) * s.z;
    var out: Spot;
    // The corner whose cell it is in, or is the least out of.
    var least = NOT_NEAR;
    var near = v.x;
    var off = vec2<f32>(0.0);
    for (var i = 0u; i < 3u; i++) {
        if smooth_around[v[i]][0] == AROUND_NONE {
            continue;
        }
        let step = steps_to(v[i], v.x) * s.x + steps_to(v[i], v.y) * s.y + steps_to(v[i], v.z) * s.z;
        let out_of = max(abs(step.x), abs(step.y));
        if out_of < least {
            least = out_of;
            near = v[i];
            off = step;
        }
    }
    if least <= CELL_MOST {
        out = spline(near, off);
    } else {
        out = patch_of(corner(v.x), corner(v.y), corner(v.z), s);
    }
    out.at = off_skin(out.at, lift);
    return out;
}

// The point of the patch of `a`, `b` and `c` with `s` of each.
fn patch_of(a: Corner, b: Corner, c: Corner, s: vec3<f32>) -> Spot {
    let ab = control(a, b);
    let ba = control(b, a);
    let bc = control(b, c);
    let cb = control(c, b);
    let ca = control(c, a);
    let ac = control(a, c);
    // The six control points of the sides, and the one inside as the article sets it, half as far
    // again past their mean as that is past the middle of the corners.
    let middle = (ab + ba + bc + cb + ca + ac) / 4.0 - (a.at + b.at + c.at) / 6.0;
    let q = s * s;
    var out: Spot;
    out.at = a.at * (q.x * s.x) + b.at * (q.y * s.y) + c.at * (q.z * s.z)
        + 3.0 * (ab * (q.x * s.y) + ba * (q.y * s.x) + bc * (q.y * s.z) + cb * (q.z * s.y)
            + ca * (q.z * s.x) + ac * (q.x * s.z))
        + middle * (6.0 * s.x * s.y * s.z);
    out.normal = a.normal * s.x + b.normal * s.y + c.normal * s.z;
    return out;
}

// The point of the garment with `thirds` of each corner of the triangle `v`: one of the ten it is
// drawn on.
fn drawn_at(v: vec3<u32>, thirds: vec3<u32>) -> Spot {
    var near = 0u;
    var far = 0u;
    for (var i = 0u; i < 3u; i++) {
        if thirds[i] == 3u {
            let a = corner(v[i]);
            return Spot(off_skin(a.at, a.lift), a.normal);
        } else if thirds[i] == 2u {
            near = v[i];
        } else if thirds[i] == 1u {
            far = v[i];
        }
    }
    if all(thirds == vec3<u32>(1u)) {
        return inside(v, vec3<f32>(1.0 / 3.0));
    }
    return on_side(near, far);
}

struct OnCloth {
    at: vec3<f32>,
    // Not of unit length.
    normal: vec3<f32>,
}

// Where the garment is drawn at `share` of the corners `v` of one of its triangles: for what lies
// on it. On the flat triangle of the nine that is there, not on the curve through its corners: in a
// hollow the flat one stands over the curve, by as much as a row of stitches does (0.2 mm). Shares
// below 0, a little beyond the border, go on straight from the nearest point.
fn smooth_on(v: vec3<u32>, share: vec3<f32>) -> OnCloth {
    var out: OnCloth;
    if arrayLength(&smooth_around) == 1u {
        // No neighbours (`buttons.rs`): the garment is drawn as its triangles are.
        out.at = smooth_pos[v.x].xyz * share.x + smooth_pos[v.y].xyz * share.y
            + smooth_pos[v.z].xyz * share.z;
        out.normal = smooth_normal[v.x].xyz * share.x + smooth_normal[v.y].xyz * share.y
            + smooth_normal[v.z].xyz * share.z;
        return out;
    }
    let some = max(share, vec3<f32>(0.0));
    let own = some / max(some.x + some.y + some.z, 1e-6);
    let past = share - own;
    // The whole thirds, and what is left of each: 1 in all on a flat triangle that points as the large
    // one does, 2 on one that points the other way.
    let whole = floor(3.0 * own + 1e-4);
    let rest = max(3.0 * own - whole, vec3<f32>(0.0));
    let left = 3.0 - (whole.x + whole.y + whole.z);
    if left < 0.5 {
        let spot = drawn_at(v, vec3<u32>(whole));
        out.at = spot.at;
        out.normal = spot.normal;
    } else {
        let turned = left > 1.5;
        for (var i = 0u; i < 3u; i++) {
            var one = vec3<f32>(0.0);
            one[i] = 1.0;
            let spot = drawn_at(v, vec3<u32>(whole + select(one, 1.0 - one, turned)));
            let much = select(rest[i], 1.0 - rest[i], turned);
            out.at += spot.at * much;
            out.normal += spot.normal * much;
        }
    }
    out.at += smooth_pos[v.x].xyz * past.x + smooth_pos[v.y].xyz * past.y
        + smooth_pos[v.z].xyz * past.z;
    return out;
}

struct SmoothPoint {
    at: vec3<f32>,
    // How much of each corner.
    share: vec3<f32>,
    // The corners.
    v: vec3<u32>,
    normal: vec3<f32>,
}

// Point `k` of the patch of a triangle, as `SMOOTH_PATCH` in cloth.rs numbers them: the corners,
// the two points of each side, the middle.
fn smooth_point(triangle: u32, k: u32) -> SmoothPoint {
    var thirds = array<vec3<u32>, 10>(
        vec3<u32>(3u, 0u, 0u), vec3<u32>(0u, 3u, 0u), vec3<u32>(0u, 0u, 3u),
        vec3<u32>(2u, 1u, 0u), vec3<u32>(1u, 2u, 0u),
        vec3<u32>(0u, 2u, 1u), vec3<u32>(0u, 1u, 2u),
        vec3<u32>(1u, 0u, 2u), vec3<u32>(2u, 0u, 1u),
        vec3<u32>(1u, 1u, 1u),
    );
    var out: SmoothPoint;
    out.v = vec3<u32>(
        smooth_indices[3u * triangle],
        smooth_indices[3u * triangle + 1u],
        smooth_indices[3u * triangle + 2u],
    );
    let own = thirds[k];
    out.share = vec3<f32>(own) / 3.0;
    let spot = drawn_at(out.v, own);
    out.at = spot.at;
    out.normal = spot.normal;
    return out;
}

@vertex
fn vs_smooth(@builtin(vertex_index) k: u32, @builtin(instance_index) triangle: u32) -> VertexOutput {
    let p = smooth_point(triangle, k);
    let s = p.share;
    var out: VertexOutput;
    out.clip = globals.view_proj * vec4<f32>(p.at, 1.0);
    out.world_pos = p.at;
    out.world_normal = p.normal;
    out.rest_uv = smooth_rest[p.v.x].uv * s.x + smooth_rest[p.v.y].uv * s.y
        + smooth_rest[p.v.z].uv * s.z;
    out.piece = smooth_rest[p.v.x].piece;
    out.close = smooth_trim[p.v.x].close * s.x + smooth_trim[p.v.y].close * s.y
        + smooth_trim[p.v.z].close * s.z;
    out.along = smooth_trim[p.v.x].along * s.x + smooth_trim[p.v.y].along * s.y
        + smooth_trim[p.v.z].along * s.z;
    return out;
}

@vertex
fn vs_smooth_zip(
    @builtin(vertex_index) k: u32,
    @builtin(instance_index) triangle: u32,
) -> ZipVertexOutput {
    let p = smooth_point(triangle, k);
    let s = p.share;
    var out: ZipVertexOutput;
    out.clip = globals.view_proj * vec4<f32>(p.at, 1.0);
    out.world_pos = p.at;
    out.world_normal = p.normal;
    out.rest_uv = smooth_rest[p.v.x].uv * s.x + smooth_rest[p.v.y].uv * s.y
        + smooth_rest[p.v.z].uv * s.z;
    out.piece = smooth_rest[p.v.x].piece;
    out.close = smooth_trim[p.v.x].close * s.x + smooth_trim[p.v.y].close * s.y
        + smooth_trim[p.v.z].close * s.z;
    out.along = smooth_trim[p.v.x].along * s.x + smooth_trim[p.v.y].along * s.y
        + smooth_trim[p.v.z].along * s.z;
    out.zip = smooth_zip[p.v.x] * s.x + smooth_zip[p.v.y] * s.y + smooth_zip[p.v.z] * s.z;
    return out;
}
