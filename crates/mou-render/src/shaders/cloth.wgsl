// Cloth pass (M4-T08, M4-T25): the simulated garment, opaque and two-sided, drawn after the
// body. Layouts in `cloth.rs`.
//
// Vertex buffers, world space in mm:
//   0 = positions (Float32x3 of a 16-byte vec4; w is the inverse mass, not read),
//   1 = normals   (Float32x3, stride 16; towards the face side),
//   2 = rest      (Float32x2 uv in mm at 0, Uint32 piece at 8; stride 16),
//   3 = trim      (Float32x4 closeness to seams and edges at 0, place along them at 16;
//                  stride 32).
// Triangles are counter-clockwise seen from the face side ("dritto"): `front_facing` picks
// the face, otherwise the back ("rovescio"). Never mirrored (D62).
//
// Light: the body's (same sky, ground, sun and rim), on both sides, each lit from its own. The
// cloth adds a sheen (Charlie distribution with Neubelt's visibility, the fibres lit at grazing
// angles), on the face side a gloss (GGX with the height-correlated Smith visibility and
// Schlick's Fresnel on a dielectric, drawn out across the warp for satin) and the fuzz of a
// hairy surface. The back side is the inside of the garment: dimmed, without gloss.
//
// Weave: procedural, in the rest uv (weft, warp; mm on the flat piece), so it follows the
// grain and never swims. Every pattern fades into its mean before its repeat gets as small as
// two pixels (`seen`): from afar only the wide unevenness of the yarns is left, and nothing
// flickers.
//
// Seams and edges: where two pieces meet the cloth turns into a groove; a finished edge is
// folded, doubled as far as its row of stitches. Both are relief (the normal tips along the
// slope of a height that depends on the distance from the line, so the light says which side
// is which) and a little shade, in mm of the flat piece. A pixel that spans more than a
// feature gets its mean: narrower than a pixel it only dims, and never flickers.

// Zips (`vs_zip`, `fs_zip`, only for a garment that has one): the teeth on the line of the seam,
// the two folded edges beside them, a row of stitches along each and across the end that is
// sewn. Drawn on the triangles of the garment; the slider and the stop are solids (zip.wgsl).

// Must stay identical in body.wgsl, lines.wgsl, pieces.wgsl and cloth.wgsl
// (checked by tests/shaders.rs).
struct Globals {
    view_proj: mat4x4<f32>,
    view: mat4x4<f32>,
    eye: vec3<f32>,
    // 0 for the drawn half; above 0 for the reflected half (M3-T12): its colour moves this
    // far towards white. Fills the padding after `eye`: the layout stays 192 bytes.
    mirror_tint: f32,
    viewport_px: vec2<f32>,
    px_scale: f32,
    line_bias_mm: f32,
    light_dir: vec3<f32>,
    // The body is drawn this far further from the eye along each eye ray, mm: above 0
    // only while a garment is drawn (M4-T25). Fills the padding after `light_dir`.
    body_depth_mm: f32,
    body_color: vec4<f32>,
}

// 256 bytes, `ClothUniform` in cloth.rs; the same in zip.wgsl.
struct Cloth {
    // Linear RGB of the face side; alpha ignored.
    face: vec4<f32>,
    // Linear RGB of the back side; alpha ignored.
    back: vec4<f32>,
    // x: sheen, y: sheen roughness, z: gloss, w: gloss roughness (roughnesses clamped to
    // [0.05, 1] by `cloth.rs`).
    params: vec4<f32>,
    // The pieces shown apart (M4-b M4): x the selected one, y the one under the pointer;
    // 0xffffffff for none; z the weave (`Weave` in cloth.rs). Their vertices take the colour (rgb) of `selected` / `hovered`
    // by its weight (a), on both sides.
    pieces: vec4<u32>,
    selected: vec4<f32>,
    hovered: vec4<f32>,
    // The other yarn (rgb) and its share (a).
    yarn: vec4<f32>,
    // x: repeat in mm, y: relief, z: mottle, w: wear.
    weave: vec4<f32>,
    // x: anisotropy of the gloss, y: fuzz, z: width of the thread in mm, w: pucker.
    finish: vec4<f32>,
    // Seams. x: half width of the groove in mm, y: depth, z: shade, w: distance of the row of
    // stitches in mm, 0 for none.
    seam: vec4<f32>,
    // Finished edges. x: depth of a hem in mm, y: of another edge, z: fold, w: length of a
    // stitch in mm.
    hem: vec4<f32>,
    // The thread (rgb) and how much it shows (a).
    thread: vec4<f32>,
    // Zips. x: half of what is seen of the teeth in mm, y: from a tooth to the next in mm, z: 1
    // for metal, 0 for a coil, w: distance of the rows of stitches in mm, 0 for none.
    zip: vec4<f32>,
    // The teeth (rgb), the size of the slider (a); the tape behind them, how thick a waistband
    // is in mm (a); the slider, how wide the button of a waistband is in mm (a).
    zip_teeth: vec4<f32>,
    zip_tape: vec4<f32>,
    zip_slider: vec4<f32>,
}

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var<uniform> cloth: Cloth;

// The body's light (body.wgsl): hemisphere ambient, Lambert sun, Schlick-shaped rim.
const SKY_LIGHT: vec3<f32> = vec3<f32>(0.44, 0.45, 0.47);
const GROUND_LIGHT: vec3<f32> = vec3<f32>(0.21, 0.20, 0.19);
const SUN_LIGHT: vec3<f32> = vec3<f32>(0.53, 0.53, 0.53);
const RIM_STRENGTH: f32 = 0.12;
const RIM_POWER: f32 = 3.0;
// What reaches the inside of a garment of the light.
const INSIDE_LIGHT: f32 = 0.82;
// `Weave` in cloth.rs.
const TWILL: u32 = 1u;
const SATIN: u32 = 2u;
const KNIT: u32 = 3u;
const HERRINGBONE: u32 = 4u;
// Reflectance of a dielectric (fibres) at normal incidence.
const F0: f32 = 0.04;
// Where a satin sees a second, wide light: low and from the side, so that the folds of a skirt,
// which run down, each carry a streak. Unit length.
const SIDE_LIGHT_DIR: vec3<f32> = vec3<f32>(-0.68, 0.17, 0.713);
const SIDE_LIGHT: f32 = 0.3;
const PI: f32 = 3.14159265;
// Across the ribs of a twill that climbs at 60 degrees from the weft: (sin 60, cos 60).
const TWILL_ACROSS: vec2<f32> = vec2<f32>(0.8660254, 0.5);
// The mean of the weft that shows between them.
const TWILL_WEFT: f32 = 0.42;
// `CLOTH_TRIM_REACH_MM` in cloth.rs.
const TRIM_REACH: f32 = 64.0;
// How far from its edge a fold is round, mm.
const FOLD_MM: f32 = 1.3;
// How far from the stitches the cloth is gathered, mm, and how long the gathers are.
const PUCKER_MM: f32 = 7.0;
const PUCKER_PERIOD_MM: vec2<f32> = vec2<f32>(9.0, 40.0);

// Charlie sheen distribution (Estevez and Kulla 2017).
fn d_charlie(roughness: f32, n_dot_h: f32) -> f32 {
    let inv = 1.0 / roughness;
    let sin2 = max(1.0 - n_dot_h * n_dot_h, 0.0078125);
    return (2.0 + inv) * pow(sin2, 0.5 * inv) / (2.0 * PI);
}

// Visibility of the sheen (Neubelt and Pettineo 2013).
fn v_neubelt(n_dot_v: f32, n_dot_l: f32) -> f32 {
    return 1.0 / (4.0 * (n_dot_l + n_dot_v - n_dot_l * n_dot_v));
}

// GGX distribution, alpha = roughness².
fn d_ggx(alpha: f32, n_dot_h: f32) -> f32 {
    let a2 = alpha * alpha;
    let f = (n_dot_h * a2 - n_dot_h) * n_dot_h + 1.0;
    return a2 / (PI * f * f);
}

// The same drawn out: `t_dot_h`, `b_dot_h` along the tangent and the bitangent.
fn d_ggx_aniso(at: f32, ab: f32, t_dot_h: f32, b_dot_h: f32, n_dot_h: f32) -> f32 {
    let x = t_dot_h / at;
    let y = b_dot_h / ab;
    let f = x * x + y * y + n_dot_h * n_dot_h;
    return 1.0 / (PI * at * ab * f * f);
}

// Height-correlated Smith visibility for GGX.
fn v_smith(alpha: f32, n_dot_v: f32, n_dot_l: f32) -> f32 {
    let a2 = alpha * alpha;
    let gv = n_dot_l * sqrt(n_dot_v * n_dot_v * (1.0 - a2) + a2);
    let gl = n_dot_v * sqrt(n_dot_l * n_dot_l * (1.0 - a2) + a2);
    return 0.5 / max(gv + gl, 1e-5);
}

// `rgb` of a vertex of `piece`, tinted if the piece is shown apart.
fn marked(rgb: vec3<f32>, piece: u32) -> vec3<f32> {
    if piece == cloth.pieces.x {
        return mix(rgb, cloth.selected.rgb, cloth.selected.a);
    }
    if piece == cloth.pieces.y {
        return mix(rgb, cloth.hovered.rgb, cloth.hovered.a);
    }
    return rgb;
}

// How much of a pattern of this `period` is drawn where a pixel spans `width` of it: all of it
// from five pixels a period, nothing from two.
fn seen(width: f32, period: f32) -> f32 {
    return 1.0 - smoothstep(0.2, 0.5, width / period);
}

// Integer hash of a lattice point to [0, 1): the same on every GPU.
fn hash(p: vec2<i32>) -> f32 {
    let q = bitcast<vec2<u32>>(p);
    var h = (q.x * 0x9e3779b1u) ^ (q.y * 0x85ebca77u);
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h = (h ^ (h >> 12u)) * 0x297a2d39u;
    h = h ^ (h >> 15u);
    return f32(h >> 8u) / 16777216.0;
}

// Value noise in [-1, 1] with cells of `cell` mm, faded where a pixel spans `width` mm.
fn noise(uv: vec2<f32>, width: vec2<f32>, cell: vec2<f32>) -> f32 {
    // The highest frequency of the noise repeats every two cells.
    let shown = seen(width.x, 2.0 * cell.x) * seen(width.y, 2.0 * cell.y);
    let p = uv / cell;
    let i = floor(p);
    let f = p - i;
    let w = f * f * (3.0 - 2.0 * f);
    let c = vec2<i32>(i);
    let a = mix(hash(c), hash(c + vec2<i32>(1, 0)), w.x);
    let b = mix(hash(c + vec2<i32>(0, 1)), hash(c + vec2<i32>(1, 1)), w.x);
    return shown * (2.0 * mix(a, b, w.y) - 1.0);
}

// The cloth at `uv` (mm; weft, warp), a pixel spanning `width` mm of each: x the height of the
// yarns, y the unevenness of the cloth, both in [-1, 1] about a mean of 0; z the other yarn that
// shows, or below 0 to have it from these.
fn cloth_pattern(uv: vec2<f32>, width: vec2<f32>) -> vec3<f32> {
    let period = cloth.weave.x;
    let turn = 2.0 * PI / period;
    let across = width.x + width.y;
    switch cloth.pieces.z {
        case TWILL: {
            // Three over, one under: ribs at 60 degrees from the weft, `period` apart, each
            // four ends of warp wide.
            let rib_seen = seen(dot(width, TWILL_ACROSS), period);
            let rib = cos(dot(uv, vec2<f32>(TWILL_ACROSS.x, -TWILL_ACROSS.y)) * turn);
            // The weft shows in a dot where it goes over an end, in the hollow of the ribs.
            let end = period / (4.0 * TWILL_ACROSS.x);
            let over = 0.5 + 0.5 * cos(uv.x * 2.0 * PI / end);
            let hollow = smoothstep(0.35, 0.95, 0.5 - 0.5 * rib);
            let dots = mix(0.5, over, seen(width.x, end));
            let weft = mix(TWILL_WEFT, 2.0 * hollow * dots, rib_seen);
            // Ends of uneven thickness: thin and short along the warp, and a grain.
            let slub = 0.45 * noise(uv, width, vec2<f32>(0.5, 7.0))
                + 0.4 * noise(uv, width, vec2<f32>(1.1, 16.0))
                + 0.3 * noise(uv, width, vec2<f32>(2.2, 3.5))
                // Bundles of ends that took more or less dye: long streaks down the warp, wide
                // enough to be left of a denim when the whole garment is in view (D205).
                + 0.28 * noise(uv, width, vec2<f32>(3.5, 90.0));
            return vec3<f32>(rib * rib_seen, slub, weft);
        }
        case SATIN: {
            return vec3<f32>(
                cos(uv.x * turn) * seen(width.x, period),
                noise(uv, width, vec2<f32>(3.0, 90.0)),
                -1.0,
            );
        }
        case KNIT: {
            // Columns of V: the two legs of each stitch lean towards its middle.
            let column = uv.x / period;
            let leg = abs(fract(column) - 0.5);
            let v = cos((uv.y / period + 1.1 * leg) * 2.0 * PI);
            let groove = cos(column * 2.0 * PI);
            let height = 0.5 * v - 0.5 * groove;
            let heather = 0.7 * noise(uv, width, vec2<f32>(1.3, 3.0))
                + 0.35 * noise(uv, width, vec2<f32>(3.0, 7.0));
            return vec3<f32>(height * seen(across, period), heather, -1.0);
        }
        case HERRINGBONE: {
            // Stripes of 8 repeats, the diagonal turning at each.
            let stripe = abs(fract(uv.x / (16.0 * period)) - 0.5) * 16.0 * period;
            let rib = cos((uv.y + stripe) * turn) * seen(across, period);
            // The two diagonals catch the light differently: the stripes show from afar.
            let side = clamp((stripe / period - 4.0) * 2.0, -1.0, 1.0)
                * seen(width.x, 16.0 * period);
            let melange = 0.2 * side + 0.6 * noise(uv, width, vec2<f32>(1.4, 1.4))
                + 0.35 * noise(uv, width, vec2<f32>(3.5, 3.5));
            return vec3<f32>(rib, melange, -1.0);
        }
        default: {
            // Plain: one over, one under.
            let over = cos(uv.x * turn) * cos(uv.y * turn) * seen(max(width.x, width.y), period);
            let slub = 0.6 * noise(uv, width, vec2<f32>(1.5, 18.0))
                + 0.6 * noise(uv, width, vec2<f32>(18.0, 1.5));
            return vec3<f32>(over, slub, -1.0);
        }
    }
}

// A bump of half width `s` at distance `d` from its middle, as a pixel of `px` mm sees it:
// wider and lower, the same in all.
fn bump(d: f32, s: f32, px: f32) -> f32 {
    let wide = s * s + 0.16 * px * px;
    return exp(-0.5 * d * d / wide) * s * inverseSqrt(wide);
}

// How much of a relief `size` mm wide shows as a slope where a pixel spans `px` mm: its two
// sides cancel out within one pixel.
fn relief(size: f32, px: f32) -> f32 {
    return 1.0 - smoothstep(0.5, 2.0, px / size);
}

// What the seams and the edges do to the cloth at a point.
struct Trim {
    // The slope of the height along the distance from the line, and along the line.
    slope: vec2<f32>,
    // What is left of the light.
    light: f32,
    // How much thread covers the cloth.
    thread: f32,
}

// A row of stitches `at` mm from the line, at `d`; `along` it; pixels of `px` and `px_along`
// mm. The thread sinks between its ends.
fn stitches(d: f32, at: f32, along: f32, px: f32, px_along: f32) -> Trim {
    let width = cloth.finish.z;
    let len = cloth.hem.w;
    let off = d - at;
    // Rounded dashes, three quarters of the row.
    let shown = seen(px_along, len);
    let wave = 0.5 + 0.5 * cos(2.0 * PI * along / len);
    let edge = clamp(px_along / len * 2.0, 0.08, 0.5);
    let dash = mix(0.75, smoothstep(0.15 - edge, 0.15 + edge, wave), shown);
    let row = bump(off, 0.5 * width, px);
    var out: Trim;
    let sink = 1.6 * width;
    let g = exp(-0.5 * off * off / (sink * sink)) * relief(2.0 * sink, px);
    out.slope = vec2<f32>(cloth.hem.z * 0.9 * off / sink * g, 0.0);
    // The holes of the needle, and the shade of the thread on the cloth.
    out.light = 1.0 - 0.30 * bump(off, 1.3 * width, px) * mix(0.8, 1.2 - 0.5 * dash, shown);
    out.thread = row * dash;
    return out;
}

// `row`: whether its row of stitches passes here.
// A seam at distance `d`, the place `along` it, and what a pixel spans of each, mm.
fn seam_at(d: f32, along: f32, px: f32, px_along: f32, row: bool) -> Trim {
    let s = cloth.seam.x;
    var out: Trim;
    let g = exp(-0.5 * d * d / (s * s));
    // The cloth rolls into the seam: steep at its lip, and a wide, faint shoulder.
    let shoulder = 3.5 * s;
    let wide = exp(-0.5 * d * d / (shoulder * shoulder));
    out.slope = vec2<f32>(
        cloth.seam.y
            * (1.6 * d / s * g * relief(2.0 * s, px)
                + 0.45 * d / shoulder * wide * relief(2.0 * shoulder, px)),
        0.0,
    );
    out.light = (1.0 - cloth.seam.z * bump(d, 0.6 * s, px))
        * (1.0 - 0.22 * cloth.seam.z * bump(d, shoulder, px));
    out.thread = 0.0;
    if row {
        let sewn = stitches(d, cloth.seam.w, along, px, px_along);
        out.slope += sewn.slope;
        out.light *= sewn.light;
        out.thread = sewn.thread;
    }
    return out;
}

// A finished edge folded `depth` mm deep.
fn edge_at(d: f32, depth: f32, along: f32, px: f32, px_along: f32) -> Trim {
    var out = stitches(d, depth, along, px, px_along);
    let fold = cloth.hem.z;
    // The fold turns away at the edge; past the stitches the cloth is single again.
    out.slope.x += fold * 1.3 * exp(-d / FOLD_MM) * relief(2.0 * FOLD_MM, px);
    let past = d - depth - 2.0;
    out.slope.x -= fold * 0.35 * exp(-0.5 * past * past) * relief(3.0, px);
    out.light *= 1.0 - 0.25 * fold * bump(past, 1.2, px);
    return out;
}

// `CLOTH_ZIP_REACH_MM` and `CLOTH_ZIP_OPEN_MM` in zip.rs.
const ZIP_REACH: f32 = 40.0;
const ZIP_OPEN: f32 = 16384.0;

// Where a point is on the nearest zip.
struct Zip {
    // The distance from its line, mm; at least `ZIP_REACH` for none.
    d: f32,
    // From the end of the slider, and from there to the other end, mm; below 0 past them.
    from_start: f32,
    to_end: f32,
    // Whether each of the two is sewn (1) or open on the border (0).
    stops: vec2<f32>,
    side: f32,
    // What a pixel to the right and one down change the distance and the place by.
    d_x: f32,
    d_y: f32,
    z_x: f32,
    z_y: f32,
}

fn no_zip() -> Zip {
    return Zip(ZIP_REACH, 0.0, 0.0, vec2<f32>(0.0), 0.0, 0.0, 0.0, 0.0, 0.0);
}

// What a zip does to the cloth at a point.
struct ZipLook {
    // The slope of the height away from the line, and along it.
    slope: vec2<f32>,
    light: f32,
    thread: f32,
    // How much of the pixel is teeth and tape, their colour, and how much of that is metal.
    cover: f32,
    color: vec3<f32>,
    metal: f32,
}

// The mean of a tooth of metal over its row.
const TOOTH_MEAN: f32 = 0.52;
// The mean of the ribs of a coil.
const COIL_MEAN: f32 = 0.72;

fn zip_at(zip: Zip, px: f32, px_along: f32) -> ZipLook {
    var out: ZipLook;
    let half = cloth.zip.x;
    let pitch = cloth.zip.y;
    let d = zip.d;
    let inside = min(zip.from_start + (1.0 - zip.stops.x) * ZIP_OPEN,
        zip.to_end + (1.0 - zip.stops.y) * ZIP_OPEN);
    let open = clamp(inside / max(px_along, 1e-3) + 0.5, 0.0, 1.0);

    // The share of the pixel between the two folded edges.
    let span = max(px, 1e-3);
    let between = (clamp(d + 0.5 * span, -half, half) - clamp(d - 0.5 * span, -half, half)) / span;
    out.cover = between * open;
    let shown = seen(px_along, pitch);
    let turn = 2.0 * PI * zip.from_start / pitch;
    let across = d / max(half, 1e-3);
    if cloth.zip.z > 0.5 {
        // Each side has its teeth, half a pitch from those of the other; they pass the middle.
        let own = select(-cos(turn), cos(turn), zip.side > 0.0);
        let mine = smoothstep(-0.35, 0.25, own) * (1.0 - smoothstep(0.78, 0.92, across));
        let other = smoothstep(-0.35, 0.25, -own) * (1.0 - smoothstep(0.16, 0.30, across));
        let tooth = mix(TOOTH_MEAN, max(mine, other), shown);
        out.color = mix(cloth.zip_tape.rgb, cloth.zip_teeth.rgb, tooth);
        out.metal = tooth;
        let lean = select(sin(turn), -sin(turn), (zip.side > 0.0) == (mine >= other));
        out.slope = vec2<f32>(0.5 * across * shown, 0.8 * lean * shown);
    } else {
        // A coil: one rounded rib after the other, leaning to the middle.
        let rib = cos(turn + 2.2 * across);
        let height = mix(COIL_MEAN, 0.5 + 0.5 * smoothstep(-0.9, 0.7, rib), shown);
        out.color = mix(cloth.zip_tape.rgb, cloth.zip_teeth.rgb, height)
            * (1.0 - 0.30 * bump(d, 0.22, px));
        out.metal = 0.0;
        out.slope = vec2<f32>(-0.7 * across * shown, 0.6 * sin(turn + 2.2 * across) * shown);
    }
    // The two edges stand over the teeth and shade them.
    out.color *= 1.0 - 0.5 * smoothstep(half - 0.9, half, d) * relief(1.6, px);

    // The edges are folded: they turn down to the teeth, and lie flat beyond.
    let lip = max(d - half, 0.0);
    var edge = vec2<f32>(0.0);
    edge.x = (1.2 * exp(-lip / 0.7) + 0.16 * exp(-lip / 3.0)) * relief(2.0, px) * open;
    var light = 1.0 - open * (0.45 * bump(d - half, 0.35, px) + 0.12 * exp(-lip / 1.6));
    out.thread = 0.0;
    let at = cloth.zip.w;
    if at > 0.0 {
        // Down one side, across below the stop, up the other.
        let past = max(-zip.to_end * zip.stops.y, -zip.from_start * zip.stops.x);
        let below = past + at - 3.0;
        let turned = below > d;
        let sewn = stitches(max(d, below), at, select(zip.from_start, d, turned),
            select(px, px_along, turned), select(px_along, px, turned));
        let row = select(1.0, 0.0, max(d, below) > at + 3.0);
        edge += sewn.slope.x * row
            * select(vec2<f32>(1.0, 0.0),
                vec2<f32>(0.0, select(-1.0, 1.0, zip.to_end < zip.from_start)), turned);
        light *= mix(1.0, sewn.light, row);
        out.thread = sewn.thread * row * (1.0 - out.cover);
    }
    // The slider lies on it.
    let size = cloth.zip_teeth.a;
    let under = vec2<f32>(d / (4.6 * size), max(abs(zip.from_start - 7.0) - 5.0 * size, 0.0) / 2.5);
    light *= 1.0 - 0.45 * exp(-0.5 * dot(under, under)) * relief(8.0 * size, px);
    out.slope = mix(edge, out.slope, out.cover);
    out.light = light;
    return out;
}

// The light a polished metal of `color` sends to the eye `v`; the same in zip.wgsl.
fn metal(n: vec3<f32>, v: vec3<f32>, color: vec3<f32>) -> vec3<f32> {
    let l = globals.light_dir;
    let n_dot_l = max(dot(n, l), 0.0);
    let n_dot_v = clamp(dot(n, v), 1e-2, 1.0);
    let h = normalize(l + v);
    let up = 2.0 * dot(n, v) * n.y - v.y;
    let around = mix(GROUND_LIGHT * 0.4, SKY_LIGHT * 1.9, smoothstep(-0.4, 0.9, up));
    let spot = PI * n_dot_l * d_ggx(0.13, max(dot(n, h), 0.0)) * v_smith(0.13, n_dot_v, n_dot_l);
    return color * (0.6 * around + SUN_LIGHT * (0.3 * n_dot_l + min(0.5 * spot, 2.0)));
}

// The dye goes off the two folded edges of a zip as off any other.
fn unsewn_ridge(d: f32, px: f32) -> f32 {
    return bump(d - cloth.zip.x - 0.9, 0.6, px);
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    // Rest uv (mm), for the weave; and the piece, for the marks.
    @location(2) rest_uv: vec2<f32>,
    @location(3) @interpolate(flat) piece: u32,
    // Two seams, the hem, the other edge: `ClothTrim` in cloth.rs.
    @location(4) close: vec4<f32>,
    @location(5) along: vec4<f32>,
}

@vertex
fn vs_main(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) rest_uv: vec2<f32>,
    @location(3) piece: u32,
    @location(4) close: vec4<f32>,
    @location(5) along: vec4<f32>,
) -> VertexOutput {
    var out: VertexOutput;
    out.clip = globals.view_proj * vec4<f32>(position, 1.0);
    out.world_pos = position;
    out.world_normal = normal;
    out.rest_uv = rest_uv;
    out.piece = piece;
    out.close = close;
    out.along = along;
    return out;
}

struct ZipVertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) rest_uv: vec2<f32>,
    @location(3) @interpolate(flat) piece: u32,
    @location(4) close: vec4<f32>,
    @location(5) along: vec4<f32>,
    // `ClothZipVertex` in zip.rs.
    @location(6) zip: vec4<f32>,
}

@vertex
fn vs_zip(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) rest_uv: vec2<f32>,
    @location(3) piece: u32,
    @location(4) close: vec4<f32>,
    @location(5) along: vec4<f32>,
    @location(6) zip: vec4<f32>,
) -> ZipVertexOutput {
    var out: ZipVertexOutput;
    out.clip = globals.view_proj * vec4<f32>(position, 1.0);
    out.world_pos = position;
    out.world_normal = normal;
    out.rest_uv = rest_uv;
    out.piece = piece;
    out.close = close;
    out.along = along;
    out.zip = zip;
    return out;
}

@fragment
fn fs_main(in: VertexOutput, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return shade(in, front, no_zip());
}

@fragment
fn fs_zip(in: ZipVertexOutput, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let dx = dpdx(in.zip);
    let dy = dpdy(in.zip);
    let open = step(vec2<f32>(0.5 * ZIP_OPEN), in.zip.yz);
    var zip: Zip;
    zip.d = max(ZIP_REACH - in.zip.x, 0.0);
    zip.from_start = in.zip.y - ZIP_OPEN * open.x;
    zip.to_end = in.zip.z - ZIP_OPEN * open.y;
    zip.stops = 1.0 - open;
    zip.side = in.zip.w;
    zip.d_x = -dx.x;
    zip.d_y = -dy.x;
    zip.z_x = dx.y;
    zip.z_y = dy.y;
    var cloth_in: VertexOutput;
    cloth_in.clip = in.clip;
    cloth_in.world_pos = in.world_pos;
    cloth_in.world_normal = in.world_normal;
    cloth_in.rest_uv = in.rest_uv;
    cloth_in.piece = in.piece;
    cloth_in.close = in.close;
    cloth_in.along = in.along;
    return shade(cloth_in, front, zip);
}

// The cloth at a point, with what `zip` does to it.
fn shade(in: VertexOutput, front: bool, zip: Zip) -> vec4<f32> {
    // Interpolated normals shorten: renormalise. A zero normal (not yet computed, degenerate
    // fan) falls back to "up" instead of producing NaN.
    let len2 = dot(in.world_normal, in.world_normal);
    var n = vec3<f32>(0.0, 1.0, 0.0);
    if len2 > 1e-12 {
        n = in.world_normal * inverseSqrt(len2);
    }
    // The back side is lit from its own side.
    n = select(-n, n, front);

    // Derivatives first, outside any branch.
    let dx = dpdx(in.world_pos);
    let dy = dpdy(in.world_pos);
    let ux = dpdx(in.rest_uv);
    let uy = dpdy(in.rest_uv);
    let width = abs(ux) + abs(uy);
    // The distance grows as the closeness shrinks.
    let near_x = -dpdx(in.close);
    let near_y = -dpdy(in.close);
    let along_x = dpdx(in.along);
    let along_y = dpdy(in.along);

    // Every line within reach, with the relief it gives the cloth: a hem over a seam
    // is both.
    let dist = max(vec4<f32>(TRIM_REACH) - in.close, vec4<f32>(0.0));
    let ee = dot(dx, dx);
    let ff = dot(dx, dy);
    let gg = dot(dy, dy);
    let area2 = max(ee * gg - ff * ff, 1e-12);
    var tip = vec3<f32>(0.0);
    var trim_light = 1.0;
    var thread = 0.0;
    var worn = 0.0;
    // Between the ends of a zip its seam is not sewn: no groove there and no row of stitches.
    let zipped = zip.d < 12.0;
    let unsewn = zipped && zip.from_start + (1.0 - zip.stops.x) * ZIP_OPEN > 0.0
        && zip.to_end + (1.0 - zip.stops.y) * ZIP_OPEN > 0.0;
    for (var k = 0u; k < 4u; k += 1u) {
        let depth = select(cloth.hem.y, cloth.hem.x, k == 2u && in.along.z > 0.0);
        let reach = select(depth + 12.0, max(cloth.seam.w + 6.0, 24.0 * cloth.seam.x), k < 2u);
        if dist[k] >= min(reach, TRIM_REACH) {
            continue;
        }
        // Two edges, one of them in the channel of the hems: the stitches turn at their corner.
        if k >= 2u && in.along.z < 0.0 && dist[5u - k] < dist[k] {
            continue;
        }
        if k < 2u && unsewn && abs(dist[k] - zip.d) < 0.05 {
            continue;
        }
        let d = dist[k];
        let gx = near_x[k];
        let gy = near_y[k];
        let px = length(vec2<f32>(gx, gy));
        let px_along = length(vec2<f32>(along_x[k], along_y[k]));
        var t: Trim;
        if k < 2u {
            // No row beside a dart. A row ends where another seam is nearer, and crosses a dart.
            let other = 1u - k;
            let row = cloth.seam.w > 0.0 && in.along[k] > 0.0
                && (d <= dist[other] || in.along[other] <= 0.0);
            t = seam_at(d, in.along[k], px, px_along, row);
            // Two seams share the corner between them, and the end of one that goes on in the
            // other is not two grooves.
            let share = clamp(0.5 + 0.5 * (dist[other] - d) / cloth.seam.x, 0.0, 1.0);
            t.slope *= share;
            t.light = mix(1.0, t.light, share);
        } else {
            t = edge_at(d, depth, in.along[k], px, px_along);
        }
        // Away from the line, on the surface: the gradient of the distance.
        // Its length is 1 but for the stretch; in a sliver it is anything.
        var away = ((gg * gx - ff * gy) * dx + (ee * gy - ff * gx) * dy) / area2;
        away /= max(1.0, length(away));
        let row = select(d - depth, d, k < 2u);
        let gather = cloth.finish.w * exp(-abs(row) / PUCKER_MM)
            * noise(vec2<f32>(in.along[k], 13.0 * f32(in.piece)), vec2<f32>(px_along, 0.0),
                PUCKER_PERIOD_MM);
        tip += away * t.slope.x + cross(n, away) * 0.35 * gather;
        trim_light *= t.light;
        thread = max(thread, t.thread);
        // The dye goes first where the doubled cloth stands out: beside the groove of a seam,
        // on the fold of an edge; more on the crests of the gathers.
        let ridge = select(bump(d, 1.2, px), bump(d - 2.2 * cloth.seam.x, 0.7 * cloth.seam.x, px),
            k < 2u);
        let crest = 0.55 + 0.45 * noise(vec2<f32>(in.along[k], 31.0 * f32(in.piece)),
            vec2<f32>(px_along, 0.0), vec2<f32>(3.5, 40.0));
        worn = max(worn, ridge * crest);
    }
    var look: ZipLook;
    look.cover = 0.0;
    look.light = 1.0;
    look.color = vec3<f32>(0.0);
    look.metal = 0.0;
    if zipped {
        let px = length(vec2<f32>(zip.d_x, zip.d_y));
        let px_along = length(vec2<f32>(zip.z_x, zip.z_y));
        look = zip_at(zip, px, px_along);
        var away = ((gg * zip.d_x - ff * zip.d_y) * dx + (ee * zip.d_y - ff * zip.d_x) * dy) / area2;
        away /= max(1.0, length(away));
        var down = ((gg * zip.z_x - ff * zip.z_y) * dx + (ee * zip.z_y - ff * zip.z_x) * dy) / area2;
        down /= max(1.0, length(down));
        tip = tip * (1.0 - look.cover) + away * look.slope.x + down * look.slope.y;
        thread = max(thread * (1.0 - look.cover), look.thread);
        worn = max(worn * (1.0 - look.cover),
            unsewn_ridge(zip.d, px) * select(0.0, 0.8, unsewn));
        trim_light = mix(trim_light, 1.0, look.cover) * look.light;
    }
    // At the silhouette the derivatives say nothing: never tipped by more than 45 degrees.
    tip /= max(1.0, length(tip));
    n = normalize(n - tip);

    let pattern = cloth_pattern(in.rest_uv, width);
    var weft = pattern.z;
    if weft < 0.0 {
        weft = clamp(0.5 - 0.5 * pattern.x + 0.35 * pattern.y, 0.0, 1.0);
    }
    let share = min(cloth.yarn.a * weft + cloth.weave.w * worn, 1.0);
    let yarns = mix(select(cloth.back.rgb, cloth.face.rgb, front), cloth.yarn.rgb, share);
    let uneven = (1.0 + cloth.weave.z * pattern.y)
        * (1.0 - cloth.weave.y * (0.5 - 0.5 * pattern.x));
    let sewn = mix(yarns * uneven, cloth.thread.rgb, cloth.thread.a * thread);
    let base = mix(marked(sewn, in.piece), look.color, look.cover) * trim_light;

    let to_eye = globals.eye - in.world_pos;
    let v = to_eye * inverseSqrt(max(dot(to_eye, to_eye), 1e-12));
    let l = globals.light_dir;
    let n_dot_l = max(dot(n, l), 0.0);
    let n_dot_v = clamp(dot(n, v), 1e-4, 1.0);
    let fuzz = cloth.finish.y;
    let edge = 1.0 - n_dot_v;
    let rim = RIM_STRENGTH * pow(edge, RIM_POWER) + fuzz * 0.6 * edge * edge;
    let ambient = mix(GROUND_LIGHT, SKY_LIGHT, 0.5 * n.y + 0.5);
    // Hairs carry the light past the edge of the shade.
    let wrap = 0.25 * fuzz;
    let sun = max((dot(n, l) + wrap) / (1.0 + wrap), 0.0);

    // The warp in the world, from the derivatives, laid on the smooth normal.
    let det = ux.x * uy.y - ux.y * uy.x;
    let along = (dy * ux.x - dx * uy.x) * sign(det);
    let warp = along - n * dot(n, along);
    let warp2 = dot(warp, warp);
    let satin = front && cloth.finish.x > 0.0 && warp2 > 1e-12;
    let t = warp * inverseSqrt(max(warp2, 1e-12));
    let b = cross(n, t);
    let alpha = cloth.params.w * cloth.params.w;
    // Narrow along the floats of the warp, wide across them.
    let stretch = sqrt(1.0 - 0.9 * cloth.finish.x);

    // The diffuse sun is `base · SUN · n·l` (an albedo times the irradiance, the π of the
    // Lambert BRDF folded in): the lobes take the same π.
    var lobes = vec3<f32>(0.0);
    if n_dot_l > 0.0 {
        let h = normalize(l + v);
        let n_dot_h = max(dot(n, h), 0.0);
        let sheen = d_charlie(cloth.params.y, n_dot_h) * v_neubelt(n_dot_v, n_dot_l);
        let fresnel = F0 + (1.0 - F0) * pow(1.0 - max(dot(v, h), 0.0), 5.0);
        var d = d_ggx(alpha, n_dot_h);
        if satin {
            d = d_ggx_aniso(alpha * stretch, alpha / stretch, dot(t, h), dot(b, h), n_dot_h);
        }
        let gloss = select(0.0, d * v_smith(alpha, n_dot_v, n_dot_l) * fresnel, front);
        lobes = PI * n_dot_l * SUN_LIGHT
            * (cloth.params.x * sheen * base + vec3<f32>(cloth.params.z * gloss));
    }
    if satin {
        let side = max(dot(n, SIDE_LIGHT_DIR), 0.0);
        let h = normalize(SIDE_LIGHT_DIR + v);
        let d = d_ggx(alpha, max(dot(n, h), 0.0));
        // Tinted by the yarn: light that went through the filaments.
        lobes += PI * side * SIDE_LIGHT * cloth.finish.x * d * v_smith(alpha, n_dot_v, side)
            * mix(base, vec3<f32>(1.0), 0.12);
    }
    let diffuse = base * (ambient + SUN_LIGHT * sun + vec3<f32>(rim));
    var lit = diffuse + lobes;
    let shine = look.cover * look.metal * cloth.zip.z;
    if shine > 0.0 {
        lit = mix(lit, metal(n, v, look.color) * trim_light, shine);
    }
    return vec4<f32>(lit * select(INSIDE_LIGHT, 1.0, front), 1.0);
}
