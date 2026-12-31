// Waistband pass (M8-T17): the strip above the border of the garment and its button. Appended
// to cloth.wgsl, whose uniforms, light and stitches it uses, and to skin.wgsl: one module,
// `band.rs`.
//
// The strip is a tube with a round top, `thickness` deep, standing on the border. One instance
// per column of `band.rs`: the quads from it to the next, as one triangle strip along the
// profile. Where the border is comes from the buffer of the solver; from there the strip goes
// straight up, as the paper is cut: as wide at the top as at the foot. Only the skin, read
// from the field the garment collides with, moves it, and only outwards, where it would be
// inside the body or on it. The CPU never knows where either is.
//
// The casing of an elastic is gathered: the strip is longer on paper than the border it stands on
// (`gathered`), and has the folds of that, as shade alone.
//
// Up is the other way for a band that hangs from its border (`Head::up`), and for a cuff the way its
// sleeve goes: the axis of the ring, away from the garment.

// `BandColumn` in band.rs.
struct Column {
    at: vec2<u32>,
    share: f32,
    along: f32,
    lift: f32,
    cap: f32,
    joint: f32,
    ring: f32,
}

// `BandHead` in band.rs.
struct Head {
    columns: vec2<u32>,
    first: u32,
    ring: u32,
    height: f32,
    up: f32,
    button: f32,
    open: f32,
}

@group(2) @binding(0) var<storage, read> positions: array<vec4<f32>>;
@group(2) @binding(1) var<storage, read> columns: array<Column>;
@group(2) @binding(2) var<storage, read> heads: array<Head>;

// The nearest to the skin the inner side of the band is, mm: as far as the cloth is posed.
const REST_MM: f32 = 2.0;
// The steps up from the border: 20 mm each for the highest band.
const CLIMB: u32 = 4u;
// Within this the field tells how far the skin is (`TRUSTED_MM` of `sdf.rs`), mm.
const TRUSTED_MM: f32 = 13.0;
// The piece the vertices say they are of: none of the garment, for the marks.
const BAND_PIECE: u32 = 65535u;
const HALF_PI: f32 = 1.57079633;

fn unit_or(v: vec3<f32>, otherwise: vec3<f32>) -> vec3<f32> {
    let len2 = dot(v, v);
    return select(otherwise, v * inverseSqrt(max(len2, 1e-12)), len2 > 1e-8);
}

// Column `i` of the ring of `head`, any whole number of turns away.
fn ring_column(head: Head, i: i32) -> Column {
    let n = i32(head.ring);
    return columns[head.first + u32(((i % n) + n) % n)];
}

// Where the border is at column `i` of the ring.
fn border(head: Head, i: i32) -> vec3<f32> {
    let c = ring_column(head, i);
    return mix(positions[c.at.x].xyz, positions[c.at.y].xyz, c.share);
}

// The columns of the ring its axis is read from.
const AXIS_COLUMNS: i32 = 16;

// Where the band goes from its border. For a cuff that is the normal of the plane of the ring:
// twice the area the ring encloses, as a vector (Newell). The columns go to the right seen from
// outside with the band upwards, so it points away from the garment.
fn upward(head: Head) -> vec3<f32> {
    if head.up != 0.0 {
        return vec3<f32>(0.0, head.up, 0.0);
    }
    let first = border(head, 0);
    var before = vec3<f32>(0.0);
    var area = vec3<f32>(0.0);
    for (var k = 1; k < AXIS_COLUMNS; k += 1) {
        let here = border(head, (k * i32(head.ring)) / AXIS_COLUMNS) - first;
        area += cross(before, here);
        before = here;
    }
    return unit_or(area, vec3<f32>(0.0, -1.0, 0.0));
}

struct Place {
    at: vec3<f32>,
    // Up along the band there.
    up: vec3<f32>,
}

// The inner side of the band `h` mm along `up` at column `i` of the ring.
fn climb(head: Head, i: i32, h: f32, up: vec3<f32>) -> Place {
    let own = border(head, i);
    // A band is stiff: what the border does from one vertex to the next is gone a little higher.
    // The quartic through seven columns: a mean, or a parabola, would draw the round in where it
    // bends the most, at the sides.
    let even = (131.0 * own + 75.0 * (border(head, i - 1) + border(head, i + 1))
        - 30.0 * (border(head, i - 2) + border(head, i + 2))
        + 5.0 * (border(head, i - 3) + border(head, i + 3))) / 231.0;
    let soft = smoothstep(0.0, 8.0, h);
    var q = mix(own, even, soft);
    var tangent = up;
    let step = h / f32(CLIMB);
    for (var k = 0u; k < CLIMB; k += 1u) {
        q += up * step;
        let there = skin_at(q);
        let n = unit_or(there.xyz, vec3<f32>(0.0));
        let known = 1.0 - smoothstep(TRUSTED_MM - 4.0, TRUSTED_MM, abs(there.w));
        // Level, so that the band keeps its height.
        let level = select(n - up * dot(up, n), vec3<f32>(n.x, 0.0, n.z), head.up != 0.0);
        let away = level / max(dot(level, level), 0.25);
        q += away * (known * soft * max(REST_MM - there.w, 0.0));
        // Where it lies on skin that comes out going up it leans as the skin does.
        let lies = known * (1.0 - smoothstep(REST_MM, REST_MM + 2.0, there.w));
        tangent = unit_or(up - lies * min(dot(up, n), 0.0) * n, up);
    }
    return Place(q, tangent);
}

struct Stand {
    at: vec3<f32>,
    out: vec3<f32>,
    up: vec3<f32>,
    // To the right, seen from outside.
    right: vec3<f32>,
}

// The same with the directions of the band there.
fn stand(head: Head, i: i32, h: f32) -> Stand {
    let up = upward(head);
    let here = climb(head, i, h, up);
    let right = unit_or(climb(head, i + 1, h, up).at - climb(head, i - 1, h, up).at,
        vec3<f32>(1.0, 0.0, 0.0));
    let out = unit_or(cross(right, here.up), vec3<f32>(0.0, 0.0, 1.0));
    return Stand(here.at, out, here.up, right);
}

// The same at a column that may be between two of the ring.
fn stand_at(head: Head, column: f32, h: f32) -> Stand {
    if head.up == 0.0 {
        return cuff_at(head, column, h);
    }
    let i = i32(floor(column));
    let a = stand(head, i, h);
    let t = fract(column);
    if t == 0.0 {
        return a;
    }
    let b = stand(head, i + 1, h);
    return Stand(mix(a.at, b.at, t), unit_or(mix(a.out, b.out, t), a.out),
        unit_or(mix(a.up, b.up, t), a.up), unit_or(mix(a.right, b.right, t), a.right));
}

// How far along the ring a cuff gives with what one place of it asks for, columns.
const GIVE_REACH: f32 = 3.0;
// The most it gives, a share of its height.
const GIVE_MOST: f32 = 0.1;
// The heights a cuff is held clear of the skin at, shares of its own.
const CUFF_ROWS: i32 = 3;
// The most a cuff goes over to let the hand through, a share of its height: with what it
// gives it stays within 5 degrees of the axis of its sleeve.
const OVER_MOST: f32 = 0.06;

// How much of the way over a cuff has gone `x` of the way up it, and its slope: from its seam at once,
// then less and less.
fn gone_over(x: f32) -> vec2<f32> {
    return vec2<f32>(x * (2.0 - x), 2.0 - 2.0 * x);
}

// The way out of the border at a point between `before` and `after`, square to `up`.
fn way_out(before: vec3<f32>, after: vec3<f32>, up: vec3<f32>) -> vec3<f32> {
    return unit_or(cross(after - before, up), vec3<f32>(0.0, 0.0, 1.0));
}

// Where the top of a cuff goes, mm, square to `up`. A cuff does not stretch: where the hand is in the
// way on one side the whole of it goes over, into the room it has on the other. Every level of it moves
// by one vector, so it stays as long round as it is cut. It is the least move that leaves the skin
// behind all round, by steps towards what is missing the most (the relaxation of Agmon 1954, weighted
// by the square of what is missing: it goes smoothly with the garment).
fn cuff_over(head: Head, up: vec3<f32>) -> vec3<f32> {
    // The way that gains the most there, for a millimetre of the top; what is missing.
    var asked: array<vec4<f32>, 48>;
    var most = 0.0;
    for (var k = 0; k < AXIS_COLUMNS; k += 1) {
        let foot = border(head, (k * i32(head.ring)) / AXIS_COLUMNS);
        for (var row = 1; row <= CUFF_ROWS; row += 1) {
            let x = f32(row) / f32(CUFF_ROWS);
            let there = skin_at(foot + up * (x * head.height));
            let n = unit_or(there.xyz, vec3<f32>(0.0));
            let short = REST_MM - there.w;
            most = max(most, short);
            asked[3 * k + row - 1] = vec4<f32>((n - up * dot(up, n)) * gone_over(x).x, short);
        }
    }
    var over = vec3<f32>(0.0);
    if most <= 0.0 {
        return over;
    }
    for (var turn = 0; turn < 12; turn += 1) {
        var sum = vec4<f32>(0.0);
        for (var k = 0; k < 3 * AXIS_COLUMNS; k += 1) {
            let a = asked[k];
            let short = max(a.w - dot(a.xyz, over), 0.0);
            sum += vec4<f32>(a.xyz * (short / max(dot(a.xyz, a.xyz), 0.2)), 1.0) * (short * short);
        }
        over += sum.xyz / max(sum.w, 1e-9);
    }
    return over * min(1.0, OVER_MOST * head.height / max(length(over), 1e-6));
}

// The curve through the points of the border at column `r`, and its slope (Catmull and Rom 1974).
// `soft` of what the border does from one vertex to the next is gone, as in `climb`.
fn ring_curve(p: array<vec3<f32>, 12>, first: i32, r: f32, soft: f32) -> array<vec3<f32>, 2> {
    var n = p;
    let k = i32(floor(r)) - first;
    var q: array<vec3<f32>, 4>;
    for (var j = 0; j < 4; j += 1) {
        let c = k - 1 + j;
        let even = (131.0 * n[c] + 75.0 * (n[c - 1] + n[c + 1]) - 30.0 * (n[c - 2] + n[c + 2])
            + 5.0 * (n[c - 3] + n[c + 3])) / 231.0;
        q[j] = mix(n[c], even, soft);
    }
    let t = fract(r);
    let a = 0.5 * (q[2] - q[0]);
    let b = q[0] - 2.5 * q[1] + 2.0 * q[2] - 0.5 * q[3];
    let c = 0.5 * (q[3] - q[0]) + 1.5 * (q[1] - q[2]);
    return array<vec3<f32>, 2>(q[1] + t * (a + t * (b + t * c)), a + t * (2.0 * b + t * 3.0 * c));
}

// A cuff at column `r`, `h` mm from its border. It is pressed and stiff: where the skin is in the way
// it goes over as one (`cuff_over`); where that is not enough it gives, with what is beside it.
fn cuff_at(head: Head, r: f32, h: f32) -> Stand {
    let up = upward(head);
    let first = i32(floor(r)) - 5;
    var p: array<vec3<f32>, 12>;
    for (var j = 0; j < 12; j += 1) {
        p[j] = border(head, first + j);
    }
    let over = cuff_over(head, up);
    // The fourth power: near the largest of what is asked for, never less, and smooth.
    var sum = 0.0;
    var slope = 0.0;
    for (var j = 1; j < 11; j += 1) {
        let x = (r - f32(first + j)) / GIVE_REACH;
        if abs(x) >= 1.0 {
            continue;
        }
        let near = (1.0 - x * x) * (1.0 - x * x);
        let away = way_out(p[j - 1], p[j + 1], up);
        var asked = 0.0;
        for (var row = 1; row <= CUFF_ROWS; row += 1) {
            let y = f32(row) / f32(CUFF_ROWS);
            let gone = gone_over(y).x;
            let there = skin_at(p[j] + up * (y * head.height) + over * gone);
            // Only from skin that faces the way it gives: out of a thumb, or of the ribs beside the
            // arm, there is no way there.
            let face = dot(unit_or(there.xyz, vec3<f32>(0.0)), away);
            asked = max(asked, smoothstep(0.3, 0.7, face) * (REST_MM - there.w) / (max(face, 0.5) * gone));
        }
        let own = near * asked;
        sum += own * own * own * own;
        slope += own * own * own * asked * (-4.0 * x * (1.0 - x * x) / GIVE_REACH);
    }
    // What is asked, up to the most a stiff strip gives, without a corner.
    let all = sqrt(sqrt(sum));
    let most = GIVE_MOST * head.height;
    let give = most * tanh(all / most);
    let more = (1.0 - give * give / (most * most)) * slope / max(all * all * all, 1e-9);
    let gone = gone_over(h / head.height);
    let curve = ring_curve(p, first, r, smoothstep(0.0, 8.0, h));
    let along = unit_or(curve[1] - up * dot(up, curve[1]), vec3<f32>(1.0, 0.0, 0.0));
    let away = cross(along, up);
    let moved = over + away * give;
    let rib = unit_or(up + moved * (gone.y / head.height), up);
    let right = unit_or(curve[1] + away * (more * gone.x), along);
    let out = unit_or(cross(right, rib), away);
    return Stand(curve[0] + up * h + moved * gone.x, out, rib, right);
}

// The columns on either side whose lengths are compared.
const GATHER_REACH: u32 = 4u;

// How many times longer the strip is on paper than the border under it, around column `k`: 1 for a
// band cut to its border.
fn gathered(head: Head, k: u32) -> f32 {
    let last = head.columns.x + head.columns.y - 1u;
    let first = max(k, head.columns.x + GATHER_REACH) - GATHER_REACH;
    let end = min(k + GATHER_REACH, last);
    var there = 0.0;
    var before = vec3<f32>(0.0);
    for (var i = first; i <= end; i += 1u) {
        let c = columns[i];
        let here = mix(positions[c.at.x].xyz, positions[c.at.y].xyz, c.share);
        there += select(distance(here, before), 0.0, i == first);
        before = here;
    }
    return (columns[end].along - columns[first].along) / max(there, 1e-3);
}

// From one fold of a casing to the next, mm of paper.
const RUCHE_MM: f32 = 11.0;
// The slope of their sides, and what is left of the light between them.
const RUCHE_SLOPE: f32 = 0.55;
const RUCHE_LIGHT: f32 = 0.72;

// The folds at `along` mm of paper, `up` of the height: the slope to the right, and how deep it is.
// No two are alike, and they lean a little.
fn ruches(along: f32, up: f32) -> vec2<f32> {
    let turn = 6.2831853 * along / RUCHE_MM + 1.9 * sin(along / 13.7) + 1.3 * sin(along / 5.9 + 1.1 * up);
    let large = 0.75 + 0.25 * sin(along / 9.3 + 2.0);
    return vec2<f32>(large * cos(turn), large * (0.5 - 0.5 * sin(turn)));
}

fn thickness() -> f32 {
    return cloth.zip_tape.a;
}

// How far out the inner side is at a column `lift` layers up.
fn lifted(lift: f32) -> f32 {
    return lift * thickness();
}

struct BandOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) rest_uv: vec2<f32>,
    @location(3) close: vec4<f32>,
    @location(4) along: vec4<f32>,
    // Along the band and up it, mm; its middle; 1 on the side that is seen.
    @location(5) on: vec4<f32>,
    // To the right; how much of the folds of a casing it has.
    @location(6) right: vec4<f32>,
}

// `profile`: x the share of the height, y thicknesses more, z thicknesses out of the inner
// side, w the direction of the surface, in quarters of a turn from outwards to upwards.
@vertex
fn vs_band(
    @location(0) profile: vec4<f32>,
    @location(1) next: u32,
    @location(2) band: u32,
    @builtin(instance_index) index: u32,
) -> BandOutput {
    var out: BandOutput;
    let head = heads[band];
    let c = columns[index + next];
    if index + 1u >= head.columns.x + head.columns.y
        || (head.up == 0.0 && index < head.first + head.ring) {
        // The last column: nothing to go to. The ring of a cuff: only read.
        out.clip = vec4<f32>(0.0, 0.0, 0.0, 1.0);
        return out;
    }
    let deep = thickness();
    let up = profile.x * head.height + profile.y * deep;
    let s = stand_at(head, c.ring, max(up, 0.0));
    let turn = profile.w * HALF_PI;
    // An end is closed by the strip that brings its outline to the inner side.
    let shut = c.cap != 0.0;
    let ending = columns[index].cap + columns[index + 1u].cap;
    let depth = lifted(c.lift) + select(profile.z * deep, 0.0, shut);
    let world = s.at + s.out * depth + s.up * min(up, 0.0);
    out.world_pos = world;
    out.world_normal = select(s.out * cos(turn) + s.up * sin(turn), s.right * ending,
        ending != 0.0);
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    // The grain runs along the band; the inner side goes on from the outer one.
    let inner = profile.z < 0.25;
    out.rest_uv = vec2<f32>(select(up, 2.0 * head.height - up, inner), c.along);
    // From the end that is above.
    let end = columns[head.columns.x + head.columns.y - 1u].along;
    let from_end = select(c.along, end - c.along, head.open < 0.0);
    out.close = vec4<f32>(TRIM_REACH - max(up, 0.0), c.joint,
        select(0.0, TRIM_REACH - from_end, head.open != 0.0), TRIM_REACH - (head.height - up));
    out.along = vec4<f32>(c.along + 1.0, -1.0 - up, -1.0 - up, c.along + 1.0);
    // The buttonhole of a cuff is nearer to that end.
    let nearer = select(0.0, BUTTON_AT - CUFF_BUTTON_AT, head.up == 0.0);
    let folded = select(smoothstep(1.1, 1.3, gathered(head, index + next)), 0.0,
        head.up == 0.0 || head.open != 0.0);
    out.right = vec4<f32>(s.right, folded);
    out.on = vec4<f32>(from_end + nearer, up, 0.5 * head.height, select(abs(head.open), 0.0, inner));
    return out;
}

@fragment
fn fs_band(in: BandOutput) -> @location(0) vec4<f32> {
    let px = length(fwidth(in.on.xy));
    var cloth_in: VertexOutput;
    cloth_in.clip = in.clip;
    cloth_in.world_pos = in.world_pos;
    cloth_in.world_normal = in.world_normal;
    cloth_in.rest_uv = in.rest_uv;
    cloth_in.piece = BAND_PIECE;
    cloth_in.close = in.close;
    cloth_in.along = in.along;
    // Gathered, a millimetre of paper takes less than one: the folds go sooner with the distance.
    let fold = ruches(in.rest_uv.y, in.on.y / max(2.0 * in.on.z, 1e-3));
    let folded = in.right.w * relief(0.5 * RUCHE_MM, fwidth(in.rest_uv.y));
    cloth_in.world_normal -= in.right.xyz * (folded * RUCHE_SLOPE * fold.x);
    var lit = shade(cloth_in, true, no_zip());
    lit = vec4<f32>(lit.rgb * mix(1.0, RUCHE_LIGHT, folded * fold.y), lit.a);
    // The buttonhole: a slit with its stitches around, as long as the button is wide.
    let size = cloth.zip_slider.a;
    let half = 0.5 * size + 2.5;
    let d = in.on.xy - vec2<f32>(BUTTON_AT, in.on.z);
    let off = length(vec2<f32>(max(abs(d.x) - half, 0.0), d.y));
    let there = in.on.w * step(0.5, size) * relief(4.0, px);
    let sewn = there * (1.0 - smoothstep(1.3 - 0.5 * px, 1.3 + 0.5 * px, off));
    let slit = there * bump(off, 0.35, px);
    let thread = cloth.thread.rgb * dot(lit.rgb, vec3<f32>(0.33))
        / max(dot(cloth.face.rgb, vec3<f32>(0.33)), 1e-3);
    let rgb = mix(lit.rgb, thread, 0.8 * cloth.thread.a * sewn) * (1.0 - 0.7 * slit);
    return vec4<f32>(rgb, 1.0);
}

// `BUTTON_AT_MM` of `scene::worn_band`.
const BUTTON_AT: f32 = 20.0;
// `CUFF_BUTTON_AT_MM` there.
const CUFF_BUTTON_AT: f32 = 10.0;

struct ButtonOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    // On its face, in radii; how much of it is left to see at this distance.
    @location(2) on: vec3<f32>,
}

// The button: a disc of radius 1 and height 1 (`button` in band.rs), one instance per band.
@vertex
fn vs_button(
    @location(0) at: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @builtin(instance_index) band: u32,
) -> ButtonOutput {
    var out: ButtonOutput;
    let head = heads[band];
    let size = cloth.zip_slider.a;
    if head.button < 0.0 || size <= 0.0 {
        out.clip = vec4<f32>(0.0, 0.0, 0.0, 1.0);
        return out;
    }
    let i = i32(floor(head.button));
    var a: Stand;
    var b: Stand;
    if head.up == 0.0 {
        a = cuff_at(head, head.button, 0.5 * head.height);
        b = a;
    } else {
        a = stand(head, i, 0.5 * head.height);
        b = stand(head, i + 1, 0.5 * head.height);
    }
    let t = fract(head.button);
    let n = unit_or(mix(a.out, b.out, t), a.out);
    let up = unit_or(a.up - n * dot(a.up, n), vec3<f32>(0.0, 1.0, 0.0));
    let right = cross(up, n);
    // Through the hole of the upper layer.
    let origin = mix(a.at, b.at, t) + n * (2.0 * thickness());
    let radius = 0.5 * size;
    let world = origin + radius * (right * at.x + up * at.y) + n * (at.z * 0.16 * size + 0.2);
    out.world_pos = world;
    out.world_normal = right * normal.x + up * normal.y + n * normal.z;
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    let m = globals.view_proj;
    let px = 2.0 * out.clip.w / (globals.viewport_px.y * length(vec3<f32>(m[0].y, m[1].y, m[2].y)));
    out.on = vec3<f32>(at.xy, 1.0 - smoothstep(0.25, 0.6, px / size));
    return out;
}

@fragment
fn fs_button(in: ButtonOutput) -> @location(0) vec4<f32> {
    let px = max(length(fwidth(in.on.xy)), 1e-4);
    let to_eye = globals.eye - in.world_pos;
    let v = to_eye * inverseSqrt(max(dot(to_eye, to_eye), 1e-12));
    let r = length(in.on.xy);
    let n = unit_or(in.world_normal, v);
    let light = mix(GROUND_LIGHT, SKY_LIGHT, 0.5 * n.y + 0.5)
        + SUN_LIGHT * max(dot(n, globals.light_dir), 0.0);
    let kind = cloth.zip.z;
    let color = cloth.zip_slider.rgb;
    var rgb: vec3<f32>;
    // The rim stands over the middle.
    let groove = 1.0 - 0.45 * bump(r - 0.66, 0.05, px);
    if kind > 0.5 {
        // A tack button: metal, a ring about a domed middle.
        rgb = metal(n, v, color) * groove;
    } else {
        // Four holes and the thread through them.
        let q = abs(abs(in.on.xy) - vec2<f32>(0.2));
        let hole = 1.0 - smoothstep(0.09 - 0.5 * px, 0.09 + 0.5 * px, length(q));
        let bar = (1.0 - smoothstep(0.06 - 0.5 * px, 0.06 + 0.5 * px, q.y))
            * (1.0 - smoothstep(0.2 - 0.5 * px, 0.2 + 0.5 * px, abs(in.on.x)));
        let h = normalize(globals.light_dir + v);
        let shine = 0.10 * pow(max(dot(n, h), 0.0), 40.0);
        rgb = color * light * groove * (1.0 - 0.75 * hole) + vec3<f32>(shine);
        rgb = mix(rgb, cloth.thread.rgb * light, bar * 0.9);
    }
    return vec4<f32>(mix(cloth.face.rgb * light, rgb, in.on.z), 1.0);
}
