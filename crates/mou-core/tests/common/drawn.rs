//! The points the renderer draws of the garment, asked of the shader itself: `smooth_point` of
//! `mou-render/src/shaders/cloth_smooth.wgsl` (D204, D210, D219) in a compute pass on the garment as it is
//! worn. Beside `common/drape_app.rs` and `common/shape_pass.rs`.

use glam::Vec3;
use mou_core::App;

use crate::shape_pass::{self, words};

/// The points a triangle is drawn on, as `smooth_point` numbers them: the corners, two on each side
/// (3 and 4 from the first corner to the second, and so on), the middle.
pub const POINTS: usize = 10;

/// The flat triangles a triangle is drawn as, by the numbers of their points.
pub const FLAT: [[usize; 3]; 9] = [
    [0, 3, 8],
    [3, 9, 8],
    [3, 4, 9],
    [4, 5, 9],
    [4, 1, 5],
    [8, 9, 7],
    [9, 6, 7],
    [9, 5, 6],
    [7, 6, 2],
];

/// A point of the garment as drawn.
#[derive(Clone, Copy, Debug)]
pub struct Drawn {
    pub at: Vec3,
    pub normal: Vec3,
}

/// The modules `smooth_point` is made of.
pub fn source() -> String {
    [
        include_str!("../../../mou-render/src/shaders/cloth.wgsl"),
        include_str!("../../../mou-render/src/shaders/skin.wgsl"),
        include_str!("../../../mou-render/src/shaders/cloth_smooth.wgsl"),
    ]
    .join("\n")
}

/// [`source`] that leaves the garment where the simulation has it, under the skin too (without D210).
pub fn source_unlifted() -> String {
    let mut source = source();
    for lift in ["LIFT_MM: f32 = 1.5;", "LIFT_EDGE_MM: f32 = 1.0;"] {
        assert!(source.contains(lift), "the shader has another {lift}");
        let (name, _) = lift.split_once('=').expect("a value");
        source = source.replace(lift, &format!("{name}= -1000.0;"));
    }
    source
}

/// The buffers of `cloth_smooth.wgsl` after the positions and the normals, in the order of their
/// bindings; the paper and the zip, which no point asks for, empty.
pub fn buffers(app: &App) -> Vec<Vec<u8>> {
    let drape = &app.engine().scene().drape;
    let garment = drape.garment().expect("the garment worn");
    let trim = drape.trim().iter().flatten().flatten();
    vec![
        words([0; 4]),
        words(trim.map(|x| x.to_bits())),
        words(garment.indices.iter().copied()),
        words(drape.around().iter().flatten().copied()),
        words([0; 4]),
    ]
}

/// The garment of `app` as `source` draws it: [`POINTS`] a triangle, in their order.
pub fn drawn(app: &App, source: &str) -> Vec<Drawn> {
    let garment = app.engine().scene().drape.garment();
    let points = garment.expect("the garment worn").indices.len() / 3 * POINTS;
    let source = format!(
        "{source}
@group(3) @binding(0) var<storage, read_write> found: array<vec4<f32>>;
@compute @workgroup_size(64)
fn cs_shape(@builtin(global_invocation_id) id: vec3<u32>) {{
    if 2u * id.x >= arrayLength(&found) {{
        return;
    }}
    let p = smooth_point(id.x / {POINTS}u, id.x % {POINTS}u);
    found[2u * id.x] = vec4<f32>(p.at, 1.0);
    found[2u * id.x + 1u] = vec4<f32>(p.normal, 0.0);
}}"
    );
    let found = shape_pass::run(app, &source, true, &buffers(app), 2 * points);
    let points = found.as_chunks::<2>().0.iter();
    points
        .map(|[at, normal]| Drawn {
            at: at.truncate(),
            normal: normal.truncate().normalize_or_zero(),
        })
        .collect()
}
