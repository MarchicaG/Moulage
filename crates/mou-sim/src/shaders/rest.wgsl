// Whether the garment is at rest (M4-T17, D70, D81): the fastest vertex of the garment, how
// many vertices hold no number and the highest vertex (M4-b M3: whether it slid off the
// body), reduced into 16 bytes that the frame loop reads back.
// The reference is `gpu::rest::Reading`.
//
// One workgroup: each invocation walks the vertices a workgroup apart and keeps its fastest,
// then the workgroup halves its candidates until one is left. The speed of a vertex is the
// length of its velocity, mm/s. A component that is infinite or not a number is counted, not
// compared: its bits say so, whatever the compiler assumes of the arithmetic.
//
// Three storage buffers: the velocities and the positions, bound for exactly the vertices of
// the garment, and the reading. A position that is not finite is not compared.

struct Reading {
    // The fastest vertex, mm/s; 0 without vertices.
    top: f32,
    // Vertices with a velocity that is not a finite number.
    not_finite: u32,
    // Vertices read.
    vertices: u32,
    // The highest finite position of the garment, mm (y up); `LOWEST` if none is.
    top_y: f32,
}

@group(0) @binding(0) var<storage, read> vel: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> reading: Reading;
@group(0) @binding(2) var<storage, read> pos: array<vec4<f32>>;

// `gpu::rest::WORKGROUP_SIZE`.
const SIZE: u32 = 64u;
// `gpu::rest::LOWEST`: below anything, and finite.
const LOWEST: f32 = -3.0e38;

var<workgroup> tops: array<f32, 64>;
var<workgroup> bad: array<u32, 64>;
var<workgroup> highs: array<f32, 64>;

fn finite(x: f32) -> bool {
    return (bitcast<u32>(x) & 0x7f800000u) != 0x7f800000u;
}

@compute @workgroup_size(64)
fn rest_main(@builtin(local_invocation_index) i: u32) {
    let count = arrayLength(&vel);
    var top = 0.0;
    var not_finite = 0u;
    var high = LOWEST;
    for (var v = i; v < count; v += SIZE) {
        let y = pos[v].y;
        if finite(y) {
            high = max(high, y);
        }
        let w = vel[v].xyz;
        if finite(w.x) && finite(w.y) && finite(w.z) {
            let speed = length(w);
            if finite(speed) {
                top = max(top, speed);
            } else {
                not_finite += 1u;
            }
        } else {
            not_finite += 1u;
        }
    }
    tops[i] = top;
    bad[i] = not_finite;
    highs[i] = high;
    workgroupBarrier();
    for (var stride = SIZE / 2u; stride > 0u; stride /= 2u) {
        if i < stride {
            tops[i] = max(tops[i], tops[i + stride]);
            bad[i] += bad[i + stride];
            highs[i] = max(highs[i], highs[i + stride]);
        }
        workgroupBarrier();
    }
    if i == 0u {
        reading.top = tops[0];
        reading.not_finite = bad[0];
        reading.vertices = count;
        reading.top_y = highs[0];
    }
}
