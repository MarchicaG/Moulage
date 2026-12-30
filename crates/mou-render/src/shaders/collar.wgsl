// Shirt collar pass (M10): the stand, the fall turned over it and the button. Appended to cloth.wgsl,
// skin.wgsl and band.wgsl, whose light, stitches and button it draws: one module, `collar.rs`.
//
// Nothing here is simulated: a collar is pressed and stiff. Where it is follows from the garment, read
// where the solver has it, at every frame; the CPU never knows. Two strips, one instance per column of
// `collar.rs`: the quads from it to the next along a profile.
//
// The stand is a straight strip of stiff cloth sewn to a border that is not flat: it is bent, not
// stretched. For any surface the curvature vector K of a line on it has, along the surface and square
// to the line, the length the line has on the flat piece (its geodesic curvature). So the way up the
// stand is the one square to the border with `K . up` as on the paper, nearly 0: where the border climbs
// over the shoulders the stand leans in to the neck, and nothing tells it to but its border.
//
// The fall turns over the top in half a round and then goes down to the garment as a stiff
// strip does, in one even curve: it leaves the turn, spans the hollow over the seam of the neck and
// comes to lie on the cloth where its length ends.

// `CollarPoint` in collar.rs.
struct CollarPoint {
    at: vec3<u32>,
    share: vec3<f32>,
}

// `CollarGuide`.
struct CollarGuide {
    ring: f32,
    base: f32,
    wide: f32,
    deep: f32,
    rest: vec4<f32>,
    from_front: vec2<f32>,
    way: u32,
}

// `CollarColumn`.
struct CollarColumn {
    at: f32,
    along: f32,
    tall: f32,
    lift: f32,
    cap: f32,
    head: u32,
    last: u32,
    pad: u32,
}

// `CollarHead`.
struct CollarHead {
    ring: vec2<u32>,
    guides: vec2<u32>,
    stand: f32,
    button: f32,
    hole: vec2<f32>,
    len: f32,
    lap: f32,
    pad: vec2<f32>,
}

@group(2) @binding(0) var<storage, read> collar_pos: array<vec4<f32>>;
@group(2) @binding(1) var<storage, read> collar_normal: array<vec4<f32>>;
@group(2) @binding(2) var<storage, read> collar_columns: array<CollarColumn>;
@group(2) @binding(3) var<storage, read> collar_points: array<CollarPoint>;
@group(2) @binding(4) var<storage, read> collar_guides: array<CollarGuide>;
@group(2) @binding(5) var<storage, read> collar_heads: array<CollarHead>;

// The nearest to the skin the inner side of the stand is meant to be, mm.
const COLLAR_REST: f32 = 2.5;
// How much the border of the stand bends on the paper, over all of it: 1 / mm.
const STAND_BEND: f32 = 0.0012;
// The least bend of the neckline its lean is reckoned with, 1 / mm: a straight stretch says nothing.
const BEND_LEAST: f32 = 0.0111;
// The most the stand leans out and in, as a slope.
const LEAN_OUT: f32 = 0.18;
const LEAN_IN: f32 = 0.45;
// Between the under side of the fall and the garment, mm: the garment is drawn rounder than the
// triangles this reads, and off the skin (D204, D210), and the way from guide to guide still cuts a
// corner of it over the shoulders: 1.3 of it at the most (`collar_shape.rs`).
const COLLAR_CLEAR: f32 = 1.5;
// How far under the border the stand goes, in thicknesses: `TUCK` of `stand_profile` in collar.rs.
const STAND_TUCK: f32 = 0.7;
// `WAY_POINTS` of `scene::worn_collar`.
const WAY_POINTS: u32 = 8u;

fn collar_point(p: CollarPoint) -> vec3<f32> {
    return collar_pos[p.at.x].xyz * p.share.x + collar_pos[p.at.y].xyz * p.share.y
        + collar_pos[p.at.z].xyz * p.share.z;
}

// Point `i` of the ring, any whole number of turns away.
fn ring_point(head: CollarHead, i: i32) -> vec3<f32> {
    let n = i32(head.ring.y);
    return collar_point(collar_points[head.ring.x + u32(((i % n) + n) % n)]);
}

// The axis of the ring, upwards: the area it encloses, as in `upward` of band.wgsl.
fn collar_axis(head: CollarHead) -> vec3<f32> {
    let first = ring_point(head, 0);
    var before = vec3<f32>(0.0);
    var area = vec3<f32>(0.0);
    for (var k = 1; k < AXIS_COLUMNS; k += 1) {
        let here = ring_point(head, (k * i32(head.ring.y)) / AXIS_COLUMNS) - first;
        area += cross(before, here);
        before = here;
    }
    return unit_or(area, vec3<f32>(0.0, 1.0, 0.0));
}

// The weights of a uniform cubic B-spline `t` of the way from its second point to its third.
fn spline(t: f32) -> vec4<f32> {
    let s = 1.0 - t;
    return vec4<f32>(s * s * s, 3.0 * t * t * t - 6.0 * t * t + 4.0,
        3.0 * s * s * s - 6.0 * s * s + 4.0, t * t * t) / 6.0;
}

// A line up the inner side of the stand.
struct Rib {
    foot: vec3<f32>,
    up: vec3<f32>,
    out: vec3<f32>,
}

// The stand at `at` of its ring.
fn rib_at(head: CollarHead, at: f32, axis: vec3<f32>) -> Rib {
    let i = i32(floor(at));
    var n: array<vec3<f32>, 12>;
    for (var k = 0; k < 12; k += 1) {
        n[k] = ring_point(head, i - 5 + k);
    }
    let w = spline(at - floor(at));
    var rib = Rib(vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0));
    for (var j = 0; j < 4; j += 1) {
        // The parabola nearest to nine points of the ring, by its first and its second derivative
        // (Savitzky and Golay 1964): the seam of a shoulder is a corner of the garment, not of
        // the stand.
        let c = 4 + j;
        let first = (4.0 * (n[c + 4] - n[c - 4]) + 3.0 * (n[c + 3] - n[c - 3])
            + 2.0 * (n[c + 2] - n[c - 2]) + (n[c + 1] - n[c - 1])) / 60.0;
        let second = (28.0 * (n[c + 4] + n[c - 4]) + 7.0 * (n[c + 3] + n[c - 3])
            - 8.0 * (n[c + 2] + n[c - 2]) - 17.0 * (n[c + 1] + n[c - 1]) - 20.0 * n[c]) / 462.0;
        let along = unit_or(first, vec3<f32>(1.0, 0.0, 0.0));
        let upright = unit_or(axis - along * dot(axis, along), axis);
        let away = cross(along, upright);
        let bend = second / max(dot(first, first), 1e-6);
        let inwards = max(-dot(bend, away), BEND_LEAST);
        var lean = -clamp((STAND_BEND - dot(bend, upright)) / inwards, -LEAN_OUT, LEAN_IN);
        // Outwards by what the skin asks for, straight: it is stiff.
        for (var k = 1; k <= 3; k += 1) {
            let h = 0.36 * f32(k) * head.stand;
            let there = skin_at(n[c] + unit_or(upright + away * lean, upright) * h);
            let known = 1.0 - smoothstep(TRUSTED_MM - 4.0, TRUSTED_MM, abs(there.w));
            let face = max(dot(unit_or(there.xyz, away), away), 0.4);
            lean += known * max(COLLAR_REST - there.w, 0.0) / (face * h);
        }
        let up = unit_or(upright + away * lean, upright);
        rib.foot += w[j] * n[c];
        rib.up += w[j] * up;
        rib.out += w[j] * cross(along, up);
    }
    rib.up = unit_or(rib.up, axis);
    rib.out = unit_or(rib.out - rib.up * dot(rib.out, rib.up), vec3<f32>(0.0, 0.0, 1.0));
    return rib;
}

// A line across the outer side of the fall.
struct Fall {
    // The middle of the turn, its two ways, half its width and its height, and how far it goes,
    // radians.
    middle: vec3<f32>,
    out: vec3<f32>,
    up: vec3<f32>,
    round: f32,
    high: f32,
    turn: f32,
    // Where it leaves the turn and where it ends, with the way it goes there.
    leaves: vec3<f32>,
    leaves_way: vec3<f32>,
    to: vec3<f32>,
    to_way: vec3<f32>,
    // What share of the depth is in the turn.
    turned: f32,
    deep: f32,
    rest: vec4<f32>,
    from_front: vec2<f32>,
    // The garment under it, as far off as the fall lies.
    way: array<vec3<f32>, 8>,
    way_normal: array<vec3<f32>, 8>,
}

fn fall_at(head: CollarHead, at: f32, axis: vec3<f32>) -> Fall {
    var out: Fall;
    let count = i32(head.guides.y);
    let i = clamp(i32(floor(at)), 0, count - 2);
    var w = spline(at - f32(i));
    // Beyond its two ends the line of guides goes on straight: there it goes through the last.
    if i == 0 {
        w = vec4<f32>(0.0, w.y + 2.0 * w.x, w.z - w.x, w.w);
    }
    if i == count - 2 {
        w = vec4<f32>(w.x, w.y - w.w, w.z + 2.0 * w.w, 0.0);
    }
    var ring = 0.0;
    var base = 0.0;
    var wide = 0.0;
    let thick = thickness();
    for (var j = 0; j < 4; j += 1) {
        if w[j] == 0.0 {
            continue;
        }
        let g = collar_guides[head.guides.x + u32(clamp(i - 1 + j, 0, count - 1))];
        ring += w[j] * g.ring;
        base += w[j] * g.base;
        wide += w[j] * g.wide;
        out.deep += w[j] * g.deep;
        out.rest += w[j] * g.rest;
        out.from_front += w[j] * g.from_front;
        for (var k = 0u; k < WAY_POINTS; k += 1u) {
            let p = collar_points[g.way + k];
            let n = unit_or(collar_normal[p.at.x].xyz * p.share.x + collar_normal[p.at.y].xyz * p.share.y
                + collar_normal[p.at.z].xyz * p.share.z, vec3<f32>(0.0, 1.0, 0.0));
            out.way[k] += w[j] * n * (thick + COLLAR_CLEAR);
            out.way_normal[k] += w[j] * n;
        }
    }
    // Where the garment is, from the coefficients `p - (before - 2 p + after) / 6` and not from the
    // points: a cubic B-spline on the points themselves cuts a round of radius R short by h^2 / 6R,
    // which behind the shoulders is most of what the fall is held off (de Boor and Fix 1973, "Spline
    // approximation by quasiinterpolants"). The first and the last guide are their own.
    var each = array<f32, 6>();
    for (var j = 0; j < 4; j += 1) {
        let at = i - 1 + j;
        let sharp = select(0.0, w[j] / 6.0, at > 0 && at < count - 1);
        each[j] -= sharp;
        each[j + 1] += w[j] + 2.0 * sharp;
        each[j + 2] -= sharp;
    }
    for (var j = 0; j < 6; j += 1) {
        if each[j] == 0.0 {
            continue;
        }
        let way = collar_guides[head.guides.x + u32(clamp(i - 2 + j, 0, count - 1))].way;
        for (var k = 0u; k < WAY_POINTS; k += 1u) {
            out.way[k] += each[j] * collar_point(collar_points[way + k]);
        }
    }
    let rib = rib_at(head, ring, axis);
    out.out = rib.out;
    out.up = rib.up;
    out.round = 0.5 * wide * thick;
    // As high over three layers as over four: the two halves meet at the centre front.
    out.high = 1.5 * thick;
    out.middle = rib.foot + rib.up * head.stand + rib.out * (base * thick + out.round);
    // Along the middle of its thickness.
    let turn_long = 3.14159265 * (out.round - 0.5 * thick);
    out.turned = turn_long / out.deep;
    let left = out.deep - turn_long;
    let start = out.middle + rib.out * out.round;
    // Down the way on the garment, to where a round arc from the turn is as long as what is left of the
    // fall: over its chord it is longer by a 24th of its turn squared.
    var before = 0.0;
    var found = false;
    for (var k = 1u; k < WAY_POINTS; k += 1u) {
        let step = out.way[k] - out.way[k - 1u];
        let way = unit_or(step, -rib.up);
        let long = distance(out.way[k], start) * (1.0 + (1.0 - dot(way, -rib.up)) / 12.0);
        if !found {
            if k == 1u {
                before = distance(out.way[0], start);
            }
            let t = clamp((left - before) / max(long - before, 1e-3), 0.0, 1.0);
            out.to = out.way[k - 1u] + step * t;
            // From that at one point of the way to that at the next: without a corner where it
            // ends on another stretch.
            let here = unit_or(out.way[k] - out.way[max(k, 2u) - 2u], way);
            let next = unit_or(out.way[min(k + 1u, WAY_POINTS - 1u)] - out.way[k - 1u], way);
            out.to_way = mix(here, next, t);
            found = long >= left;
        }
        before = long;
    }
    let chord = unit_or(out.to - start, -rib.up);
    out.leaves_way = unit_or(mix(-rib.up, chord, 0.6), -rib.up);
    out.turn = 3.14159265 - acos(clamp(dot(out.leaves_way, -rib.up), -1.0, 1.0))
        * step(0.0, dot(out.leaves_way, rib.out));
    out.leaves = turn_point(out, 1.0);
    out.to_way = unit_or(mix(chord, out.to_way, 0.6), chord);
    return out;
}

fn turn_point(f: Fall, s: f32) -> vec3<f32> {
    let a = s * f.turn;
    return f.middle + f.up * (f.high * sin(a)) - f.out * (f.round * cos(a));
}

// The outer side `s` of the way down: from 0 to 1 over the turn, from 1 to 2 to the outer edge.
fn fall_point(f: Fall, s: f32) -> vec3<f32> {
    if s <= 1.0 {
        return turn_point(f, s);
    }
    let t = s - 1.0;
    let r = 1.0 - t;
    let long = distance(f.leaves, f.to);
    // Hermite, as long as its chord at both ends.
    var p = f.leaves * (r * r * (1.0 + 2.0 * t)) + f.to * (t * t * (3.0 - 2.0 * t))
        + long * (f.leaves_way * (t * r * r) - f.to_way * (t * t * r));
    // Never into the garment, where that is rounder than the fall.
    var nearest = 1e9;
    var push = vec3<f32>(0.0);
    for (var k = 1u; k < WAY_POINTS; k += 1u) {
        let step = f.way[k] - f.way[k - 1u];
        let u = clamp(dot(p - f.way[k - 1u], step) / max(dot(step, step), 1e-6), 0.0, 1.0);
        let off = p - f.way[k - 1u] - step * u;
        let far = dot(off, off);
        if far < nearest {
            nearest = far;
            let n = unit_or(mix(f.way_normal[k - 1u], f.way_normal[k], u), f.out);
            push = n * max(-dot(off, n), 0.0);
        }
    }
    return p + push;
}

struct CollarOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) rest_uv: vec2<f32>,
    @location(3) close: vec4<f32>,
    @location(4) along: vec4<f32>,
    // From the middle of the buttonhole along the stand and up it, mm; half its length; 1 on the
    // side that has it.
    @location(5) on: vec4<f32>,
    // What reaches it of the light.
    @location(6) light: f32,
}

// `profile` as in `vs_band`.
@vertex
fn vs_stand(
    @location(0) profile: vec4<f32>,
    @location(1) next: u32,
    @builtin(instance_index) index: u32,
) -> CollarOutput {
    var out: CollarOutput;
    let c = collar_columns[index + next];
    let own = collar_columns[index];
    if own.last == 1u {
        out.clip = vec4<f32>(0.0, 0.0, 0.0, 1.0);
        return out;
    }
    let head = collar_heads[c.head];
    let rib = rib_at(head, c.at, collar_axis(head));
    let deep = thickness();
    let up = profile.x * c.tall + profile.y * deep;
    let turn = profile.w * HALF_PI;
    let shut = c.cap != 0.0;
    let ending = own.cap + collar_columns[index + 1u].cap;
    let depth = (c.lift + select(profile.z, 0.0, shut)) * deep;
    let world = rib.foot + rib.up * up + rib.out * depth;
    let right = cross(rib.up, rib.out);
    out.world_pos = world;
    out.world_normal = select(rib.out * cos(turn) + rib.up * sin(turn), right * ending, ending != 0.0);
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    let inner = profile.z < 0.25;
    out.rest_uv = vec2<f32>(c.along, select(up, 2.0 * head.stand - up, inner));
    let from_end = min(c.along, head.len - c.along);
    // Past the centre its top is an edge; before it the fall goes on from there.
    let past = select(0.0, TRIM_REACH - (c.tall - up), from_end < head.lap);
    // The groove is where the strip goes into the garment, a little under the border.
    out.close = vec4<f32>(TRIM_REACH - max(up + STAND_TUCK * deep, 0.0), 0.0, TRIM_REACH - from_end, past);
    out.along = vec4<f32>(c.along + 1.0, 0.0, -1.0 - up, c.along + 1.0);
    out.on = vec4<f32>(c.along - head.hole.x - 0.5 * head.hole.y, up - 0.5 * head.stand,
        0.5 * head.hole.y, select(step(1.0, head.hole.y), 0.0, inner));
    // Little light comes down between the neck and the stand.
    out.light = select(1.0, mix(0.72, 1.0, clamp(up / head.stand, 0.0, 1.0)), inner);
    return out;
}

// `profile`: x the way down the fall (`fall_point`), y how far round its edge, radians: 0 on the
// outer side, pi on the under one.
@vertex
fn vs_fall(
    @location(0) profile: vec4<f32>,
    @location(1) next: u32,
    @builtin(instance_index) index: u32,
) -> CollarOutput {
    var out: CollarOutput;
    let c = collar_columns[index + next];
    let own = collar_columns[index];
    if own.last == 1u {
        out.clip = vec4<f32>(0.0, 0.0, 0.0, 1.0);
        return out;
    }
    let head = collar_heads[c.head];
    let axis = collar_axis(head);
    let s = profile.x;
    let f = fall_at(head, c.at, axis);
    let outer = fall_point(f, s);
    // The surface is smooth from guide to guide: its slope is that to a line a little beside.
    const ASIDE: f32 = 0.05;
    let aside = select(ASIDE, -ASIDE, c.at > 1.0);
    let right = (fall_point(fall_at(head, c.at + aside, axis), s) - outer) * sign(aside);
    let ends = clamp(vec2<f32>(s - 0.02, s + 0.02), vec2<f32>(0.0), vec2<f32>(2.0));
    let down = unit_or(fall_point(f, ends.y) - fall_point(f, ends.x), -f.up);
    let n = unit_or(cross(down, right), f.out);
    let shut = c.cap != 0.0;
    let ending = own.cap + collar_columns[index + 1u].cap;
    let round = select(profile.y, 3.14159265, shut);
    let half = 0.5 * thickness();
    let edge = select(sin(round), 0.0, shut);
    let world = outer + n * (half * (cos(round) - 1.0)) + down * (half * edge);
    out.world_pos = world;
    out.world_normal = select(n * cos(profile.y) + down * sin(profile.y),
        unit_or(right, f.out) * ending, ending != 0.0);
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    let share = select(f.turned + (s - 1.0) * (1.0 - f.turned), s * f.turned, s <= 1.0);
    out.rest_uv = mix(f.rest.xy, f.rest.zw, share);
    let from_edge = (1.0 - share) * f.deep;
    let from_front = mix(f.from_front.x, f.from_front.y, share);
    out.close = vec4<f32>(0.0, 0.0, TRIM_REACH - from_front, TRIM_REACH - from_edge);
    out.along = vec4<f32>(0.0, 0.0, -1.0 - share * f.deep, out.rest_uv.x + 1.0);
    // Nor under the fall.
    out.light = mix(1.0, 0.72, smoothstep(0.5 * HALF_PI, 2.0 * HALF_PI, profile.y));
    return out;
}

@fragment
fn fs_collar(in: CollarOutput) -> @location(0) vec4<f32> {
    let px = length(fwidth(in.on.xy));
    var cloth_in: VertexOutput;
    cloth_in.clip = in.clip;
    cloth_in.world_pos = in.world_pos;
    cloth_in.world_normal = in.world_normal;
    cloth_in.rest_uv = in.rest_uv;
    cloth_in.piece = BAND_PIECE;
    cloth_in.close = in.close;
    cloth_in.along = in.along;
    let lit = shade(cloth_in, true, no_zip());
    // The buttonhole, as that of a waistband.
    let off = length(vec2<f32>(max(abs(in.on.x) - in.on.z, 0.0), in.on.y));
    let there = in.on.w * relief(4.0, px);
    let sewn = there * (1.0 - smoothstep(1.3 - 0.5 * px, 1.3 + 0.5 * px, off));
    let slit = there * bump(off, 0.35, px);
    let thread = cloth.thread.rgb * dot(lit.rgb, vec3<f32>(0.33))
        / max(dot(cloth.face.rgb, vec3<f32>(0.33)), 1e-3);
    let rgb = mix(lit.rgb, thread, 0.8 * cloth.thread.a * sewn) * (1.0 - 0.7 * slit);
    return vec4<f32>(rgb * in.light, 1.0);
}

// The button of the stand: the disc of `band.rs`, one instance per collar, on the centre front.
@vertex
fn vs_collar_button(
    @location(0) at: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @builtin(instance_index) index: u32,
) -> ButtonOutput {
    var out: ButtonOutput;
    let head = collar_heads[index];
    let size = head.button;
    if size <= 0.0 {
        out.clip = vec4<f32>(0.0, 0.0, 0.0, 1.0);
        return out;
    }
    let rib = rib_at(head, 0.0, collar_axis(head));
    let right = cross(rib.up, rib.out);
    // Through the hole of the end above.
    let origin = rib.foot + rib.up * (0.5 * head.stand) + rib.out * (2.0 * thickness());
    let world = origin + 0.5 * size * (right * at.x + rib.up * at.y)
        + rib.out * (at.z * 0.16 * size + 0.2);
    out.world_pos = world;
    out.world_normal = right * normal.x + rib.up * normal.y + rib.out * normal.z;
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    let m = globals.view_proj;
    let px = 2.0 * out.clip.w / (globals.viewport_px.y * length(vec3<f32>(m[0].y, m[1].y, m[2].y)));
    out.on = vec3<f32>(at.xy, 1.0 - smoothstep(0.25, 0.6, px / size));
    return out;
}
