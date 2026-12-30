// The distance field of the skin, as the solver has it: what the cloth pass and the waistbands
// read of it (`ClothSkin` in band.rs, bound by `ClothSkin::entries`). Read only.

// `Field` of `collide.wgsl` in mou-sim.
struct Field {
    origin: vec3<f32>,
    inv_step: f32,
    dims: vec3<u32>,
    unused: u32,
}

@group(2) @binding(7) var<uniform> field: Field;
@group(2) @binding(8) var skin_field: texture_3d<f32>;

// The slope of the field at `p`, and the distance from the skin, mm.
fn skin_at(p: vec3<f32>) -> vec4<f32> {
    let top = vec3<f32>(field.dims - 1u);
    let g = clamp((p - field.origin) * field.inv_step, vec3<f32>(0.0), top);
    let low = min(vec3<u32>(g), max(field.dims, vec3<u32>(2u)) - 2u);
    let high = min(low + 1u, field.dims - 1u);
    let t = g - vec3<f32>(low);
    let v000 = textureLoad(skin_field, vec3<u32>(low.x, low.y, low.z), 0).x;
    let v100 = textureLoad(skin_field, vec3<u32>(high.x, low.y, low.z), 0).x;
    let v010 = textureLoad(skin_field, vec3<u32>(low.x, high.y, low.z), 0).x;
    let v110 = textureLoad(skin_field, vec3<u32>(high.x, high.y, low.z), 0).x;
    let v001 = textureLoad(skin_field, vec3<u32>(low.x, low.y, high.z), 0).x;
    let v101 = textureLoad(skin_field, vec3<u32>(high.x, low.y, high.z), 0).x;
    let v011 = textureLoad(skin_field, vec3<u32>(low.x, high.y, high.z), 0).x;
    let v111 = textureLoad(skin_field, vec3<u32>(high.x, high.y, high.z), 0).x;
    let x00 = mix(v000, v100, t.x);
    let x10 = mix(v010, v110, t.x);
    let x01 = mix(v001, v101, t.x);
    let x11 = mix(v011, v111, t.x);
    let slope = vec3<f32>(
        mix(mix(v100 - v000, v110 - v010, t.y), mix(v101 - v001, v111 - v011, t.y), t.z),
        mix(x10 - x00, x11 - x01, t.z),
        mix(x01, x11, t.y) - mix(x00, x10, t.y),
    ) * field.inv_step;
    return vec4<f32>(slope, mix(mix(x00, x10, t.y), mix(x01, x11, t.y), t.z));
}
