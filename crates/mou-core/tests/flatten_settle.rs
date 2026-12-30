//! Probes of the flattening (M3-T13, M3-T13b): they print, they do not judge. Run with
//! `cargo test -p mou-core --release --test flatten_settle -- --ignored --nocapture`. What
//! they found is in `docs/DECISIONS.md`, "M3-T13" and "M3-T13b".
//!
//! How far the rigid steps alone leave a piece from where it settles (the flattening as it
//! was until M3-T13b):
//!
//! - `how_far_the_rim_is_from_settled`: per piece of the reference garments and of the seven
//!   test garments, how far the rim is from where 1,000 and 20,000 steps take it, and how far
//!   it moves when the positions on the body change by one unit in the last place.
//! - `stopping_later_does_not_settle_the_rim`: the same numbers for later stops.
//! - `a_straight_centre_does_not_settle_the_rim`: the same with the centre kept straight.
//! - `a_newton_method_settles_the_rim`: the energy has one minimum, found here with a dense
//!   matrix and an energy written again from its definition.
//! - `the_corner_of_the_armhole`: the angles around the saddle next to the armhole of the
//!   bodice, on the body and on the table.
//!
//! The settling:
//!
//! - `the_job_settles`: the job against the minimum found here.
//! - `every_piece_settles`: per piece, the time to the preview and to the pattern, the units,
//!   how far the pattern is from that of a far tighter run and from that of nudged positions.
//! - `how_many_rigid_steps_before_the_settling`: what the limit on the rigid steps costs.
//! - `how_stiff_the_rim_should_be`: corners, folds and what moves, for a few stiffnesses.
//! - `before_and_after_the_settling`: every piece against the one an older build made
//!   (written by its `dump_every_piece`): rim, mouths of the darts, what it says.
//! - `against_the_trial_prints_of_m2`: the seam lines now against the PDFs of the trial.
//! - `bytes_of_every_piece`: a hash per piece, to compare two builds on one machine.

// Probes: letters as in the mathematics, and counts turned into numbers to print.
#![allow(clippy::many_single_char_names, clippy::cast_precision_loss)]

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

#[allow(clippy::duplicate_mod)]
#[path = "common/lines.rs"]
mod lines;

#[allow(dead_code)]
#[path = "common/garments.rs"]
mod garments;

#[path = "common/pdf_read.rs"]
mod pdf_read;

use std::fmt::Write as _;

use glam::{DVec2, DVec3};
use make_golden::{CHECK_SIZES, GOLDEN_SIZE, Garment, apply_size, golden_dir, replay};
use mou_core::{Document, Engine};
use mou_pattern::flatten::{FlatPiece, FlatShape, FlattenJob};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, extract};

/// A piece to flatten: what it is, its mesh, where its vertices are on the body.
type Piece = (String, PieceMesh, Vec<DVec3>);

fn golden(garment: Garment, size: u32) -> Engine {
    let path = golden_dir().join(garment.dir()).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let doc: Document =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    replay(&mut engine, &doc);
    if size != GOLDEN_SIZE {
        apply_size(&mut engine, size, 50);
    }
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
    engine
}

/// The pieces of the document of `engine`, in the order of their ids.
fn pieces_of(engine: &Engine, what: &str, out: &mut Vec<Piece>) {
    let scene = engine.scene();
    let cut = scene.pieces.mesh().expect("the cut of the current lines");
    let body = &scene.body;
    let mut ws = PieceWorkspace::new();
    for piece in engine.document().pieces.iter() {
        let seed = body.surface_point(piece.seed).expect("a seed on the body");
        let region = cut.region_at(seed).expect("a region under the seed");
        let mut mesh = PieceMesh::new();
        assert_eq!(extract(cut, region, &mut ws, &mut mesh), Ok(()));
        let mut pos = Vec::new();
        mesh.positions(body.topology(), body.positions(), &mut pos);
        out.push((format!("{what} {}", piece.name), mesh, pos));
    }
}

/// The pieces of the two reference garments, then those of the seven test garments, at the
/// sizes 38, 44 and 54.
fn all_pieces() -> Vec<Piece> {
    let mut out = Vec::new();
    for garment in Garment::ALL {
        for size in CHECK_SIZES {
            pieces_of(
                &golden(garment, size),
                &format!("golden {garment:?} {size}"),
                &mut out,
            );
        }
    }
    for kind in garments::Kind::ALL {
        for size in garments::SIZES {
            let engine = garments::engine(kind, size, false);
            pieces_of(&engine, &format!("{} {size}", kind.name()), &mut out);
        }
    }
    out
}

/// FNV-1a over the bits of a flat piece.
fn hash(flat: &FlatPiece) -> u64 {
    let words = flat
        .uv
        .iter()
        .flat_map(|p| [p.x.to_bits(), p.y.to_bits()])
        .chain(
            flat.arc_len
                .iter()
                .flat_map(|l| [l[0].to_bits(), l[1].to_bits()]),
        )
        .chain(
            flat.sigma
                .iter()
                .map(|s| u64::from(s[0].to_bits()) << 32 | u64::from(s[1].to_bits())),
        );
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for word in words {
        for byte in word.to_le_bytes() {
            h = (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

/// The bytes of every piece, as a hash: to compare two builds on the same machine.
#[test]
#[ignore = "prints, to compare two builds"]
fn bytes_of_every_piece() {
    let mut job = FlattenJob::new();
    for (what, mesh, pos) in all_pieces() {
        assert_eq!(job.start(&mesh, &pos, None), Ok(()), "{what}");
        assert!(job.advance(u32::MAX), "{what}");
        println!(
            "{what}: {} triangles, {} steps, {:016x}",
            mesh.topo.face_count(),
            job.stats().iterations,
            hash(job.flat())
        );
    }
}

/// The farthest a vertex of `which` is in `a` from where it is in `b`, mm, once `b` is laid
/// on `a` as a rigid piece (the rotation and the shift that bring the vertices of `which`
/// nearest in the least squares sense): two patterns that differ by where they lie on the
/// table are the same pattern.
fn apart(a: &[DVec2], b: &[DVec2], which: &[u32]) -> f64 {
    let share = 1.0 / which.len() as f64;
    let centre = |uv: &[DVec2]| which.iter().map(|&v| uv[v as usize]).sum::<DVec2>() * share;
    let (ca, cb) = (centre(a), centre(b));
    let mut turn = DVec2::ZERO;
    for &v in which {
        let (p, q) = (b[v as usize] - cb, a[v as usize] - ca);
        turn += DVec2::new(p.dot(q), p.perp_dot(q));
    }
    let turn = turn.try_normalize().unwrap_or(DVec2::X);
    which
        .iter()
        .map(|&v| {
            let p = b[v as usize] - cb;
            let laid = ca + DVec2::new(turn.x * p.x - turn.y * p.y, turn.x * p.y + turn.y * p.x);
            laid.distance(a[v as usize])
        })
        .fold(0.0, f64::max)
}

/// A flattening of `mesh` at `pos` by the rigid steps alone, which stop as `limits` says
/// (`None`: after a hundred, or when one moves no vertex by a thousandth of a millimetre, as
/// the patterns did until M3-T13b).
fn settled(
    job: &mut FlattenJob,
    mesh: &PieceMesh,
    pos: &[DVec3],
    limits: Option<(u32, f64)>,
) -> (FlatPiece, u32, f64) {
    settled_shaped(job, mesh, pos, &[], limits)
}

/// The same with the rim arcs `straight` kept on a line. The rigid steps alone, as the
/// flattening was until M3-T13b: no settling after them.
fn settled_shaped(
    job: &mut FlattenJob,
    mesh: &PieceMesh,
    pos: &[DVec3],
    straight: &[u32],
    limits: Option<(u32, f64)>,
) -> (FlatPiece, u32, f64) {
    job.set_step_limits(limits.or(Some((100, 1e-3))));
    job.set_settle_limits(Some((0, 0.0)));
    let shape = FlatShape { straight };
    assert_eq!(job.start_shaped(mesh, pos, None, shape), Ok(()));
    assert!(job.advance(u32::MAX));
    job.set_step_limits(None);
    job.set_settle_limits(None);
    (
        job.flat().clone(),
        job.stats().iterations,
        job.stats().energy,
    )
}

/// The positions with every coordinate moved by one unit in its last place, up or down: what
/// another compiler, or another processor, may do to them.
fn nudged(pos: &[DVec3], seed: u64) -> Vec<DVec3> {
    let mut state = seed | 1;
    let mut next = move |x: f64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        if state & 1 == 0 {
            x.next_up()
        } else {
            x.next_down()
        }
    };
    pos.iter()
        .map(|p| DVec3::new(next(p.x), next(p.y), next(p.z)))
        .collect()
}

/// How far from settled a pattern is when its steps stop (M3-T13, a reading of M3-T07 to
/// check: the outlines that differ by millimetres between the native build and wasm32).
///
/// Per piece: the steps it takes; how far its rim (and any vertex) is from where it is after
/// 1,000 and after 20,000 steps; how far the rim after 1,000 steps is from the rim after
/// 20,000; and how far the rim moves when the positions on the body change by one unit in the
/// last place, which is all that differs between two builds.
#[test]
#[ignore = "a probe: prints what it finds (two minutes)"]
fn how_far_the_rim_is_from_settled() {
    let mut job = FlattenJob::new();
    let mut worst = [0.0f64; 5];
    println!(
        "piece: steps | rim (any vertex) to 1,000 | to 20,000 | 1,000 to 20,000 | nudged; energy"
    );
    for (what, mesh, pos) in all_pieces() {
        let all: Vec<u32> = (0..mesh.topo.vertex_count()).collect();
        let (stop, steps, energy) = settled(&mut job, &mesh, &pos, None);
        let (thousand, _, _) = settled(&mut job, &mesh, &pos, Some((1_000, 0.0)));
        let (far, far_steps, far_energy) = settled(&mut job, &mesh, &pos, Some((20_000, 0.0)));
        let nudge = (1..=4u64)
            .map(|seed| {
                let (other, _, _) = settled(&mut job, &mesh, &nudged(&pos, seed), None);
                apart(&stop.uv, &other.uv, &mesh.rim)
            })
            .fold(0.0, f64::max);
        let row = [
            apart(&stop.uv, &thousand.uv, &mesh.rim),
            apart(&stop.uv, &far.uv, &mesh.rim),
            apart(&stop.uv, &far.uv, &all),
            apart(&thousand.uv, &far.uv, &mesh.rim),
            nudge,
        ];
        println!(
            "{what}: {steps} | {:.3} ({:.3}) | {:.3} ({:.3}) | {:.3} | {:.3}; {energy:.2} -> \
             {far_energy:.2} mm² in {far_steps}",
            row[0],
            apart(&stop.uv, &thousand.uv, &all),
            row[1],
            row[2],
            row[3],
            row[4],
        );
        for (worst, now) in worst.iter_mut().zip(row) {
            *worst = worst.max(now);
        }
    }
    println!(
        "worst: rim to 1,000 {:.3}, to 20,000 {:.3} (any vertex {:.3}), 1,000 to 20,000 {:.3}, \
         nudged {:.3} mm",
        worst[0], worst[1], worst[2], worst[3], worst[4]
    );
}

/// Whether stopping later would do (M3-T13): for a few limits of the steps, over every piece,
/// the worst distance of the rim from where it is after 20,000 steps and the worst change of
/// the rim when the positions are nudged by one unit in the last place.
#[test]
#[ignore = "a probe: prints what it finds (some minutes)"]
fn stopping_later_does_not_settle_the_rim() {
    let mut job = FlattenJob::new();
    let pieces = all_pieces();
    let far: Vec<FlatPiece> = pieces
        .iter()
        .map(|(_, mesh, pos)| settled(&mut job, mesh, pos, Some((20_000, 0.0))).0)
        .collect();
    for limits in [
        None,
        Some((300, 1e-4)),
        Some((1_000, 1e-5)),
        Some((3_000, 1e-6)),
    ] {
        let (mut to_far, mut nudge, mut steps) = (0.0f64, 0.0f64, 0u32);
        let (mut over, mut count) = (0, 0);
        for ((_, mesh, pos), far) in pieces.iter().zip(&far) {
            let (stop, took, _) = settled(&mut job, mesh, pos, limits);
            steps += took;
            to_far = to_far.max(apart(&stop.uv, &far.uv, &mesh.rim));
            let (other, _, _) = settled(&mut job, mesh, &nudged(pos, 1), limits);
            let moved = apart(&stop.uv, &other.uv, &mesh.rim);
            nudge = nudge.max(moved);
            over += usize::from(moved > 0.5);
            count += 1;
        }
        println!(
            "{limits:?}: {steps} steps in all; rim {to_far:.3} mm from 20,000 steps at worst; \
             nudged {nudge:.3} mm at worst, over 0.5 mm on {over} of {count} pieces"
        );
    }
}

/// The energy the flattening makes small (triangles as rigid as they can be, a spring per
/// edge of the rim: `mou_pattern::flatten::arap`, without the links of the darts), written
/// here again with its gradient and its second derivatives, for a Newton method that goes
/// where the rigid steps only crawl to.
struct Energy {
    /// Per triangle: its corners, the edge opposite each in its own plane, twice its area,
    /// and its weight: a quarter over twice its area, more for a small one
    /// (`SMALL_FACE_MM2`).
    faces: Vec<([usize; 3], [DVec2; 3], f64, f64)>,
    /// Per edge of the rim: its ends, its length on the body, its weight.
    springs: Vec<(usize, usize, f64, f64)>,
    /// Per vertex inside a stretch of the rim: the vertex before, the vertex, the vertex
    /// after; the two edges at rest; the weight of the bending.
    bends: Vec<([usize; 3], DVec2, DVec2, f64)>,
    vertices: usize,
}

impl Energy {
    fn new(mesh: &PieceMesh, pos: &[DVec3]) -> Self {
        let mut faces = Vec::new();
        let mut area = 0.0;
        for tri in mesh.topo.triangles() {
            let [a, b, c] = tri.map(|v| pos[v as usize]);
            let (e1, e2) = (b - a, c - a);
            let along = e1.normalize();
            let z = [
                DVec2::ZERO,
                DVec2::new(e1.length(), 0.0),
                DVec2::new(e2.dot(along), e2.cross(along).length()),
            ];
            let twice = e1.cross(e2).length();
            area += 0.5 * twice;
            let w = [z[2] - z[1], z[0] - z[2], z[1] - z[0]];
            let longest = w.iter().map(|w| w.length_squared()).fold(0.0, f64::max);
            let most = twice / (mou_pattern::flatten::lscm::MIN_SHAPE * longest);
            let small = 2.0 * mou_pattern::flatten::arap::SMALL_FACE_MM2 / twice;
            faces.push((
                tri.map(|v| v as usize),
                w,
                twice,
                0.25 / twice * small.clamp(1.0, most.max(1.0)),
            ));
        }
        let scale = mou_pattern::flatten::arap::RIM_STIFFNESS * area.sqrt();
        let rim = &mesh.rim;
        let springs = (0..rim.len())
            .map(|k| {
                let (from, to) = (rim[k] as usize, rim[(k + 1) % rim.len()] as usize);
                let len = pos[from].distance(pos[to]);
                (from, to, len, scale / len)
            })
            .collect();
        let mut fabric = vec![0.0; pos.len()];
        for tri in mesh.topo.triangles() {
            for corner in 0..3 {
                let [a, b, c] = [0, 1, 2].map(|k| pos[tri[(corner + k) % 3] as usize]);
                let angle = (b - a).angle_between(c - a);
                if angle.is_finite() {
                    fabric[tri[corner] as usize] += angle;
                }
            }
        }
        let stiffness = mou_pattern::flatten::arap::RIM_BENDING_MM3;
        let mut bends = Vec::new();
        for arc in &mesh.rim_arcs {
            for k in arc.rim.start as usize + 1..arc.rim.end as usize {
                let v = [k - 1, k, (k + 1) % rim.len()].map(|k| rim[k] as usize);
                let (l1, l2) = (pos[v[0]].distance(pos[v[1]]), pos[v[1]].distance(pos[v[2]]));
                let turn = std::f64::consts::PI - fabric[v[1]];
                bends.push((
                    v,
                    DVec2::new(l1, 0.0),
                    l2 * DVec2::new(turn.cos(), turn.sin()),
                    // No stiffer than the stiffest term of the matrix (`MAX_RIM_WEIGHT`).
                    (stiffness * (l1 * l1 + l2 * l2) / (l1 * l1 * l2 * l2 * 0.5 * (l1 + l2)))
                        .min(0.5 / mou_pattern::flatten::lscm::MIN_SHAPE),
                ));
            }
        }
        Self {
            faces,
            springs,
            bends,
            vertices: pos.len(),
        }
    }

    /// The energy at `x` (per vertex, u then v); with `grad` and `hess` (dense, row major),
    /// those too. `convex`: the negative curvatures of the terms are left out, so that the
    /// second derivatives are positive semidefinite wherever `x` is.
    #[allow(clippy::too_many_lines)]
    fn at(
        &self,
        x: &[f64],
        mut derivatives: Option<(&mut [f64], &mut [f64])>,
        convex: bool,
    ) -> f64 {
        let n2 = 2 * self.vertices;
        if let Some((grad, hess)) = derivatives.as_mut() {
            grad.fill(0.0);
            hess.fill(0.0);
        }
        let mut energy = 0.0;
        // A term `weight * f(M x)` with `M` a 2 x k matrix by rows, the gradient `g` and the
        // second derivatives `h` of `f` at `M x`.
        let mut add = |index: &[usize], rows: [&[f64]; 2], g: DVec2, h: [[f64; 2]; 2]| {
            let Some((grad, hess)) = derivatives.as_mut() else {
                return;
            };
            for (a, &ia) in index.iter().enumerate() {
                grad[ia] += rows[0][a] * g.x + rows[1][a] * g.y;
                for (b, &ib) in index.iter().enumerate() {
                    let mut sum = 0.0;
                    for r in 0..2 {
                        for c in 0..2 {
                            sum += rows[r][a] * h[r][c] * rows[c][b];
                        }
                    }
                    hess[ia * n2 + ib] += sum;
                }
            }
        };
        // `scale * (|p| - rest)^2`: gradient and second derivatives, the negative ones out.
        let ring = |p: DVec2, rest: f64, scale: f64| {
            let len = p.length();
            let dir = p / len;
            let g = 2.0 * scale * (len - rest) * dir;
            let across = if convex {
                (1.0 - rest / len).max(0.0)
            } else {
                1.0 - rest / len
            };
            let mut h = [[0.0; 2]; 2];
            for r in 0..2 {
                for c in 0..2 {
                    let along = dir[r] * dir[c];
                    let unit = if r == c { 1.0 } else { 0.0 };
                    h[r][c] = 2.0 * scale * (along + across * (unit - along));
                }
            }
            (scale * (len - rest) * (len - rest), g, h)
        };
        for (tri, w, twice, quarter) in &self.faces {
            let index = [
                2 * tri[0],
                2 * tri[0] + 1,
                2 * tri[1],
                2 * tri[1] + 1,
                2 * tri[2],
                2 * tri[2] + 1,
            ];
            let u = index.map(|i| x[i]);
            // P = sum conj(W) U, Q = sum W U, as rows over (u0x, u0y, u1x, ...).
            let px = [w[0].x, w[0].y, w[1].x, w[1].y, w[2].x, w[2].y];
            let py = [-w[0].y, w[0].x, -w[1].y, w[1].x, -w[2].y, w[2].x];
            let qx = [w[0].x, -w[0].y, w[1].x, -w[1].y, w[2].x, -w[2].y];
            let qy = [w[0].y, w[0].x, w[1].y, w[1].x, w[2].y, w[2].x];
            let dot = |row: &[f64; 6]| row.iter().zip(&u).map(|(r, u)| r * u).sum::<f64>();
            let (p, q) = (
                DVec2::new(dot(&px), dot(&py)),
                DVec2::new(dot(&qx), dot(&qy)),
            );
            let scale = *quarter;
            let (e, g, h) = ring(p, 2.0 * twice, scale);
            energy += e + scale * q.length_squared();
            add(&index, [&px, &py], g, h);
            let twice_scale = 2.0 * scale;
            add(
                &index,
                [&qx, &qy],
                twice_scale * q,
                [[twice_scale, 0.0], [0.0, twice_scale]],
            );
        }
        for &(from, to, len, weight) in &self.springs {
            let index = [2 * from, 2 * from + 1, 2 * to, 2 * to + 1];
            let e = DVec2::new(x[index[2]] - x[index[0]], x[index[3]] - x[index[1]]);
            let (value, g, h) = ring(e, len, weight);
            energy += value;
            add(
                &index,
                [&[-1.0, 0.0, 1.0, 0.0], &[0.0, -1.0, 0.0, 1.0]],
                g,
                h,
            );
        }
        for &(v, a, b, weight) in &self.bends {
            let index = [
                2 * v[0],
                2 * v[0] + 1,
                2 * v[1],
                2 * v[1] + 1,
                2 * v[2],
                2 * v[2] + 1,
            ];
            let u = v.map(|v| DVec2::new(x[2 * v], x[2 * v + 1]));
            let (e1, e2) = (u[1] - u[0], u[2] - u[1]);
            // β (|e1|² + |e2|² + |a|² + |b|² − 2 |z|), z = conj(a) e1 + conj(b) e2.
            let twice = 2.0 * weight;
            let unit = [[twice, 0.0], [0.0, twice]];
            let edge: [&[f64]; 2] = [&[-1.0, 0.0, 1.0, 0.0], &[0.0, -1.0, 0.0, 1.0]];
            add(&index[..4], edge, twice * e1, unit);
            add(&index[2..], edge, twice * e2, unit);
            let zx = [-a.x, -a.y, a.x - b.x, a.y - b.y, b.x, b.y];
            let zy = [a.y, -a.x, b.y - a.y, a.x - b.x, -b.y, b.x];
            let z = DVec2::new(a.dot(e1) + b.dot(e2), a.perp_dot(e1) + b.perp_dot(e2));
            let size = z.length();
            let dir = z / size;
            energy += weight
                * (e1.length_squared()
                    + e2.length_squared()
                    + a.length_squared()
                    + b.length_squared()
                    - 2.0 * size);
            let across = if convex { 0.0 } else { -twice / size };
            let mut h = [[0.0; 2]; 2];
            for r in 0..2 {
                for c in 0..2 {
                    let unit = if r == c { 1.0 } else { 0.0 };
                    h[r][c] = across * (unit - dir[r] * dir[c]);
                }
            }
            add(&index, [&zx, &zy], -twice * dir, h);
        }
        energy
    }

    /// Newton steps from `uv` until one moves no vertex by more than `still` mm, `most` at
    /// the most: where it got to, how many steps it took, the energy there. `convex`: always
    /// with the second derivatives made positive (the projected Newton method of Teran et
    /// al. 2005); else with the true ones wherever they can be factorised, which near a
    /// minimum they can, and the positive ones elsewhere. The last number: how many steps
    /// took the true ones.
    fn newton(
        &self,
        uv: &[DVec2],
        still: f64,
        most: u32,
        convex: bool,
    ) -> (Vec<DVec2>, u32, f64, u32) {
        let n2 = 2 * self.vertices;
        let mut x: Vec<f64> = uv.iter().flat_map(|p| [p.x, p.y]).collect();
        let (mut grad, mut hess) = (vec![0.0; n2], vec![0.0; n2 * n2]);
        let mut trial = vec![0.0; n2];
        let mut steps = 0;
        let mut energy = self.at(&x, None, true);
        let mut true_steps = 0;
        while steps < most {
            // Cholesky in place; `false` if the matrix is not positive definite.
            let factor = |hess: &mut [f64]| {
                // The piece may slide and turn at no cost: a little weight on staying.
                for i in 0..n2 {
                    hess[i * n2 + i] += 1e-7;
                }
                for j in 0..n2 {
                    for k in 0..j {
                        let l = hess[j * n2 + k];
                        if l != 0.0 {
                            for i in j..n2 {
                                hess[i * n2 + j] -= hess[i * n2 + k] * l;
                            }
                        }
                    }
                    let pivot = hess[j * n2 + j];
                    if pivot.is_nan() || pivot <= 1e-9 {
                        return false;
                    }
                    let pivot = pivot.sqrt();
                    for i in j..n2 {
                        hess[i * n2 + j] /= pivot;
                    }
                }
                true
            };
            let mut exact = !convex;
            if exact {
                self.at(&x, Some((&mut grad, &mut hess)), false);
                exact = factor(&mut hess);
            }
            if !exact {
                self.at(&x, Some((&mut grad, &mut hess)), true);
                assert!(factor(&mut hess));
            }
            true_steps += u32::from(exact);
            let mut step: Vec<f64> = grad.iter().map(|g| -g).collect();
            for i in 0..n2 {
                for k in 0..i {
                    step[i] -= hess[i * n2 + k] * step[k];
                }
                step[i] /= hess[i * n2 + i];
            }
            for i in (0..n2).rev() {
                for k in i + 1..n2 {
                    step[i] -= hess[k * n2 + i] * step[k];
                }
                step[i] /= hess[i * n2 + i];
            }
            // The whole step, or the largest part of it that costs less.
            let mut part = 1.0;
            let moved = loop {
                for i in 0..n2 {
                    trial[i] = x[i] + part * step[i];
                }
                let there = self.at(&trial, None, true);
                if there <= energy || part < 1e-6 {
                    energy = energy.min(there);
                    break part * step.chunks(2).map(|s| s[0].hypot(s[1])).fold(0.0, f64::max);
                }
                part *= 0.5;
            };
            if part >= 1e-6 {
                x.copy_from_slice(&trial);
            }
            steps += 1;
            if moved <= still {
                break;
            }
        }
        let uv = x.chunks(2).map(|p| DVec2::new(p[0], p[1])).collect();
        (uv, steps, energy, true_steps)
    }
}

/// What it would take to settle a pattern (M3-T13): on the pieces whose rim is farthest from
/// settled, a Newton method on the same energy, from where the rigid steps stop. How many
/// steps it takes, how far the rim goes, and whether what it finds is one pattern: the same
/// from positions nudged by one unit in the last place, and from the piece as 20,000 rigid
/// steps leave it.
#[test]
#[ignore = "a probe: prints what it finds (some minutes: a dense matrix per step)"]
fn a_newton_method_settles_the_rim() {
    let wanted = [
        "golden Skirt 38 Dietro",
        "golden Bodice 38 Davanti",
        "golden Bodice 38 Dietro",
        "golden Bodice 44 Davanti",
        "golden Bodice 54 Davanti",
        "four gores 38 Lato sinistro",
        "princess bodice 38 Fianco davanti",
    ];
    let mut job = FlattenJob::new();
    for (what, mesh, pos) in all_pieces() {
        if !wanted.contains(&what.as_str()) {
            continue;
        }
        let energy = Energy::new(&mesh, &pos);
        let (stop, steps, at_stop) = settled(&mut job, &mesh, &pos, None);
        if job.stats().tied > 0 {
            println!("{what}: a dart is held closed, the energy here is not the whole of it");
            continue;
        }
        let (far, _, _) = settled(&mut job, &mesh, &pos, Some((20_000, 0.0)));
        let flat: Vec<f64> = stop.uv.iter().flat_map(|p| [p.x, p.y]).collect();
        let here = energy.at(&flat, None, true);
        let (convex, convex_took, at_convex, _) = energy.newton(&stop.uv, 1e-6, 400, true);
        let (newton, took, at_newton, true_steps) = energy.newton(&stop.uv, 1e-6, 400, false);
        let (from_far, far_took, at_far, _) = energy.newton(&far.uv, 1e-6, 400, false);
        let other_pos = nudged(&pos, 1);
        let (other_stop, _, _) = settled(&mut job, &mesh, &other_pos, None);
        let (other, other_took, _, _) =
            Energy::new(&mesh, &other_pos).newton(&other_stop.uv, 1e-6, 400, false);
        println!(
            "{what}: {steps} rigid steps, energy {at_stop:.3} (here {here:.3}); projected \
             Newton: {convex_took} steps to {at_convex:.4}; Newton: {took} steps ({true_steps} \
             with the true matrix) to {at_newton:.4}, rim moved {:.3} mm ({:.4} from the \
             projected one); from 20,000 rigid steps: {far_took} steps to {at_far:.4}, rim \
             {:.4} mm from the other; nudged: {other_took} steps, rim {:.4} mm from the other \
             (it was {:.3} at the stop)",
            apart(&stop.uv, &newton, &mesh.rim),
            apart(&convex, &newton, &mesh.rim),
            apart(&newton, &from_far, &mesh.rim),
            apart(&newton, &other, &mesh.rim),
            apart(&stop.uv, &other_stop.uv, &mesh.rim),
        );
    }
}

/// Whether a centre kept straight settles sooner (M3-T13): the pieces of the reference
/// garments, which are half garments, with their centre free and held. Held, the piece can
/// neither slide nor turn; what is slow is something else.
#[test]
#[ignore = "a probe: prints what it finds"]
fn a_straight_centre_does_not_settle_the_rim() {
    let mut job = FlattenJob::new();
    let mut worst = [[0.0f64; 2]; 2];
    for (what, mesh, pos) in all_pieces().into_iter().take(12) {
        let centre: Vec<u32> = (0..mesh.rim_arcs.len())
            .filter(|&arc| {
                mesh.arc_vertices(arc)
                    .all(|v| pos[v as usize].x.abs() < 1.0)
            })
            .map(|arc| u32::try_from(arc).expect("few arcs"))
            .collect();
        assert_eq!(centre.len(), 1, "{what}");
        let mut row = [[0.0; 2]; 2];
        let mut steps = [0; 2];
        let mut tight = [[0.0f32; 2]; 2];
        for (held, straight) in [&[][..], &centre[..]].into_iter().enumerate() {
            let (stop, took, _) = settled_shaped(&mut job, &mesh, &pos, straight, None);
            let (far, _, _) = settled_shaped(&mut job, &mesh, &pos, straight, Some((20_000, 0.0)));
            let (other, _, _) = settled_shaped(&mut job, &mesh, &nudged(&pos, 1), straight, None);
            steps[held] = took;
            tight[held] = [100.0 * stop.tight, 100.0 * far.tight];
            row[held] = [
                apart(&stop.uv, &far.uv, &mesh.rim),
                apart(&stop.uv, &other.uv, &mesh.rim),
            ];
            for (worst, now) in worst[held].iter_mut().zip(row[held]) {
                *worst = worst.max(now);
            }
        }
        println!(
            "{what}: free {} steps, rim {:.3} mm from 20,000 steps, nudged {:.3}, tight \
             {:.2}% (settled {:.2}%); held {} steps, {:.3} mm, nudged {:.3}, tight {:.2}% \
             (settled {:.2}%)",
            steps[0],
            row[0][0],
            row[0][1],
            tight[0][0],
            tight[0][1],
            steps[1],
            row[1][0],
            row[1][1],
            tight[1][0],
            tight[1][1],
        );
    }
    println!("worst: free {:.3?}, held {:.3?}", worst[0], worst[1]);
}

/// The corner on the printed armhole of the bodice (review of M2, M3-T03: 46–47° from size
/// 48 up, next to the saddle at vertex 8340 of the body). What the flattening does there:
/// around the saddle and along the rim next to it, the angles on the body and on the table.
#[test]
#[ignore = "a probe: prints what it finds"]
fn the_corner_of_the_armhole() {
    const SADDLES: [usize; 3] = [8340, 8338, 8337];
    let mut job = FlattenJob::new();
    for size in [44, 48, 54] {
        let engine = golden(Garment::Bodice, size);
        let body: Vec<DVec3> = engine
            .scene()
            .body
            .positions()
            .iter()
            .map(|p| DVec3::new(f64::from(p.x), f64::from(p.y), f64::from(p.z)))
            .collect();
        let mut pieces = Vec::new();
        pieces_of(&engine, &format!("Bodice {size}"), &mut pieces);
        for (what, mesh, pos) in &pieces {
            let (flat, steps, _) = settled(&mut job, mesh, pos, None);
            let (far, _, _) = settled(&mut job, mesh, pos, Some((20_000, 0.0)));
            let tris = mesh.topo.triangles();
            // The angle of the corner `v` of `tri`, on the body and on the table.
            let corner = |tri: &[u32; 3], v: u32, uv: &[DVec2]| {
                let k = tri.iter().position(|&c| c == v).expect("a corner");
                let (a, b, c) = (
                    tri[k] as usize,
                    tri[(k + 1) % 3] as usize,
                    tri[(k + 2) % 3] as usize,
                );
                let on_body = (pos[b] - pos[a]).angle_between(pos[c] - pos[a]);
                let (p, q) = (uv[b] - uv[a], uv[c] - uv[a]);
                (on_body, p.perp_dot(q).atan2(p.dot(q)))
            };
            let around = |v: u32, uv: &[DVec2]| {
                tris.iter()
                    .filter(|tri| tri.contains(&v))
                    .map(|tri| corner(tri, v, uv))
                    .fold((0.0, 0.0), |sum, angle| (sum.0 + angle.0, sum.1 + angle.1))
            };
            for saddle in SADDLES {
                let Some(v) = (0..pos.len()).find(|&v| pos[v].distance(body[saddle]) < 1e-9) else {
                    continue;
                };
                let v = u32::try_from(v).expect("few vertices");
                if mesh.rim.contains(&v) {
                    println!("{what}: body vertex {saddle} is on the rim");
                    continue;
                }
                let (on_body, on_table) = around(v, &flat.uv);
                let nearest = (0..mesh.rim.len())
                    .min_by(|&a, &b| {
                        let d = |k: usize| pos[mesh.rim[k] as usize].distance(pos[v as usize]);
                        d(a).total_cmp(&d(b))
                    })
                    .expect("a rim");
                println!(
                    "{what} ({steps} steps): body vertex {saddle} inside, {:.2} mm from the rim; \
                     around it {:.1} deg on the body ({:+.1} over a turn), {:.1} on the table",
                    pos[mesh.rim[nearest] as usize].distance(pos[v as usize]),
                    on_body.to_degrees(),
                    on_body.to_degrees() - 360.0,
                    on_table.to_degrees(),
                );
                // The triangles around it: area, and by how much each corner there
                // changes.
                for tri in tris.iter().filter(|tri| tri.contains(&v)) {
                    let (a, b) = corner(tri, v, &flat.uv);
                    let p = tri.map(|c| pos[c as usize]);
                    let area = 0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length();
                    let on_rim = tri.iter().filter(|c| mesh.rim.contains(c)).count();
                    println!(
                        "    triangle of {area:7.2} mm2, {on_rim} corners on the rim: {:6.1} deg \
                         on the body, {:+6.1} on the table",
                        a.to_degrees(),
                        (b - a).to_degrees()
                    );
                }
                // The rim next to it: how much it turns at each vertex on the body (a
                // straight angle less the fabric of the piece there), on the table, and on
                // the table after 20,000 steps.
                let count = mesh.rim.len();
                for step in 0..13_usize {
                    let k = (nearest + count + step - 6) % count;
                    let offset = i64::try_from(step).expect("a few steps") - 6;
                    let (before, at, after) = (
                        mesh.rim[(k + count - 1) % count],
                        mesh.rim[k],
                        mesh.rim[(k + 1) % count],
                    );
                    let turn = |uv: &[DVec2]| {
                        let (p, q) = (
                            uv[at as usize] - uv[before as usize],
                            uv[after as usize] - uv[at as usize],
                        );
                        p.perp_dot(q).atan2(p.dot(q)).to_degrees()
                    };
                    let (fabric, _) = around(at, &flat.uv);
                    println!(
                        "    rim {offset:+}: edge {:5.2} mm, turns {:+6.1} deg on the body, \
                         {:+6.1} on the table, {:+6.1} after 20,000 steps",
                        pos[at as usize].distance(pos[after as usize]),
                        180.0 - fabric.to_degrees(),
                        turn(&flat.uv),
                        turn(&far.uv),
                    );
                }
            }
        }
    }
}

/// The settling of the job against the minimum found here (M3-T13b).
#[test]
#[ignore = "a probe: prints what it finds"]
fn the_job_settles() {
    let wanted = [
        "golden Skirt 38 Dietro",
        "golden Bodice 38 Davanti",
        "golden Bodice 38 Dietro",
        "golden Bodice 54 Davanti",
        "four gores 38 Lato sinistro",
        "princess bodice 38 Fianco davanti",
    ];
    let mut job = FlattenJob::new();
    for (what, mesh, pos) in all_pieces() {
        if !wanted.contains(&what.as_str()) {
            continue;
        }
        let energy = Energy::new(&mesh, &pos);
        job.set_step_limits(Some((20_000, 0.0)));
        job.set_settle_limits(Some((0, 0.0)));
        assert_eq!(job.start(&mesh, &pos, None), Ok(()));
        assert!(job.advance(u32::MAX));
        let far = job.flat().clone();
        job.set_step_limits(None);
        job.set_settle_limits(None);
        let (least, _, at_least, _) = energy.newton(&far.uv, 1e-9, 400, false);

        let clock = std::time::Instant::now();
        assert_eq!(job.start(&mesh, &pos, None), Ok(()));
        assert!(job.preview(u32::MAX));
        let shown = clock.elapsed().as_secs_f64() * 1e3;
        let preview = job.flat().clone();
        assert!(job.advance(u32::MAX));
        let whole = clock.elapsed().as_secs_f64() * 1e3;
        let (flat, stats) = (job.flat().clone(), *job.stats());
        job.set_settle_limits(Some((2_000, 1e-9)));
        assert_eq!(job.start(&mesh, &pos, None), Ok(()));
        assert!(job.advance(u32::MAX));
        job.set_settle_limits(None);
        let tight = job.flat().clone();
        println!(
            "{what}: preview in {shown:.2} ms ({} steps), {:.3} mm from the minimum; settled \
             {} in {} units, {whole:.2} ms in all, residual {:.1e}, energy {:.4} (minimum \
             {at_least:.4}); rim {:.4} mm from the minimum found here, {:.2e} from a tighter \
             run; closing moved {:.3} mm",
            stats.iterations,
            apart(&preview.uv, &least, &mesh.rim),
            stats.settled,
            stats.settle_units,
            stats.residual_mm,
            stats.energy,
            apart(&flat.uv, &least, &mesh.rim),
            apart(&flat.uv, &tight.uv, &mesh.rim),
            stats.closing.moved_mm,
        );
    }
}

/// What the settling costs and where it leaves the rim, on every piece (M3-T13b): the time
/// to the preview and to the settled pattern, the units, how far the preview was from the
/// settled rim, how far the settled rim is from that of a run ten thousand times tighter,
/// and how far it moves when the positions are nudged by one unit in the last place.
#[test]
#[ignore = "a probe: prints what it finds"]
fn every_piece_settles() {
    let mut job = FlattenJob::new();
    let mut worst = [0.0f64; 6];
    let mut unsettled = 0;
    for (what, mesh, pos) in all_pieces() {
        let run = |job: &mut FlattenJob, pos: &[DVec3]| {
            let clock = std::time::Instant::now();
            assert_eq!(job.start(&mesh, pos, None), Ok(()));
            assert!(job.preview(u32::MAX));
            let shown = clock.elapsed().as_secs_f64() * 1e3;
            let preview = job.flat().clone();
            assert!(job.advance(u32::MAX));
            let whole = clock.elapsed().as_secs_f64() * 1e3;
            (preview, job.flat().clone(), *job.stats(), shown, whole)
        };
        let (preview, flat, stats, shown, whole) = run(&mut job, &pos);
        job.set_settle_limits(Some((5_000, 1e-8)));
        let (_, tight, _, _, _) = run(&mut job, &pos);
        job.set_settle_limits(None);
        let nudge = (1..=3u64)
            .map(|seed| {
                let (_, other, _, _, _) = run(&mut job, &nudged(&pos, seed));
                apart(&flat.uv, &other.uv, &mesh.rim)
            })
            .fold(0.0, f64::max);
        let row = [
            shown,
            whole,
            f64::from(stats.settle_units),
            apart(&preview.uv, &flat.uv, &mesh.rim),
            apart(&flat.uv, &tight.uv, &mesh.rim),
            nudge,
        ];
        unsettled += usize::from(!stats.settled);
        println!(
            "{what}: {} triangles; preview {shown:.2} ms, settled {} in {} units and {whole:.2} \
             ms; the preview was {:.3} mm from it; {:.1e} mm from a tighter run; nudged {:.1e} \
             mm; tied {}; tight {:.2}% loose {:.2}% (preview {:.2}% {:.2}%)",
            mesh.topo.face_count(),
            stats.settled,
            stats.settle_units,
            row[3],
            row[4],
            row[5],
            stats.tied,
            100.0 * flat.tight,
            100.0 * flat.loose,
            100.0 * preview.tight,
            100.0 * preview.loose,
        );
        for (worst, now) in worst.iter_mut().zip(row) {
            *worst = worst.max(now);
        }
    }
    println!(
        "worst: preview {:.2} ms, settled {:.2} ms, {} units, preview {:.3} mm away, {:.1e} mm \
         from a tighter run, nudged {:.1e} mm; {unsettled} pieces not settled",
        worst[0], worst[1], worst[2], worst[3], worst[4], worst[5]
    );
}

/// The largest difference between how much the rim turns at a vertex on the table and on
/// the body (a straight angle less the fabric of the piece there), degrees, over the
/// vertices inside the stretches of the rim; and where.
fn worst_kink(mesh: &PieceMesh, pos: &[DVec3], uv: &[DVec2]) -> (f64, usize) {
    let mut fabric = vec![0.0; pos.len()];
    for tri in mesh.topo.triangles() {
        for corner in 0..3 {
            let [a, b, c] = [0, 1, 2].map(|k| pos[tri[(corner + k) % 3] as usize]);
            fabric[tri[corner] as usize] += (b - a).angle_between(c - a);
        }
    }
    let count = mesh.rim.len();
    let mut worst = (0.0, 0);
    for arc in &mesh.rim_arcs {
        for k in arc.rim.start as usize + 1..arc.rim.end as usize {
            let [p, q, r] = [k - 1, k, (k + 1) % count].map(|k| mesh.rim[k] as usize);
            let (e1, e2) = (uv[q] - uv[p], uv[r] - uv[q]);
            let flat = e1.perp_dot(e2).atan2(e1.dot(e2));
            let off = (flat - (std::f64::consts::PI - fabric[q]))
                .to_degrees()
                .abs();
            if off > worst.0 {
                worst = (off, k);
            }
        }
    }
    worst
}

/// How stiff the rim should be against bending (M3-T13b): for a few stiffnesses, on the
/// reference garments at 38 to 54, the worst corner the flattening puts in the rim, the
/// pieces it folds, how far the rim is from where it is with no stiffness, how much the
/// pieces pull.
#[test]
#[ignore = "a probe: prints what it finds"]
fn how_stiff_the_rim_should_be() {
    let mut pieces = Vec::new();
    for garment in Garment::ALL {
        for size in [38, 44, 48, 54] {
            pieces_of(
                &golden(garment, size),
                &format!("{garment:?} {size}"),
                &mut pieces,
            );
        }
    }
    let mut job = FlattenJob::new();
    let mut free: Vec<FlatPiece> = Vec::new();
    for stiffness in [0.0f64, 3.0, 10.0, 30.0, 100.0, 150.0, 200.0, 300.0] {
        job.set_rim_bending(Some(stiffness));
        let mut line = format!("EI {stiffness}:");
        let (mut folded, mut units) = (0, 0);
        let mut worst = [0.0f64; 4];
        for (k, (what, mesh, pos)) in pieces.iter().enumerate() {
            assert_eq!(job.start(mesh, pos, None), Ok(()));
            assert!(job.advance(u32::MAX));
            let flat = job.flat().clone();
            units += job.stats().settle_units;
            folded += usize::from(flat.issue.is_some_and(|issue| issue.blocks_print()));
            if stiffness == 0.0 {
                free.push(flat.clone());
            }
            let (kink, _) = worst_kink(mesh, pos, &flat.uv);
            let moved = apart(&free[k].uv, &flat.uv, &mesh.rim);
            let tighter = f64::from(100.0 * (flat.tight - free[k].tight));
            let skirt = usize::from(what.starts_with("Skirt"));
            worst[skirt] = worst[skirt].max(moved);
            worst[2] = worst[2].max(tighter);
            worst[3] = worst[3].max(kink);
            if what.starts_with("Bodice") {
                write!(
                    line,
                    " {} {kink:.0}°/{moved:.1}mm/{tighter:+.2}",
                    &what[7..]
                )
                .expect("a string");
            }
        }
        println!(
            "{line}\n    worst corner {:.1}°, rim moved {:.2} mm (bodice) {:.2} mm (skirt), tight \
             {:+.2} points at most, {folded} folded, {units} units",
            worst[3], worst[0], worst[1], worst[2]
        );
    }
}

/// How wide every dart of the flat piece is at its mouth, mm: the two lips of a dart are the
/// same points of the body in opposite order, the apex is one vertex, the mouth the other
/// end.
fn dart_mouths(mesh: &PieceMesh, uv: &[DVec2]) -> Vec<f64> {
    let mut found = Vec::new();
    for i in 0..mesh.rim_arcs.len() {
        let Some(mate) = mesh.dart_mate(i).filter(|&mate| mate > i) else {
            continue;
        };
        let lip: Vec<u32> = mesh.arc_vertices(i).collect();
        let other: Vec<u32> = mesh.arc_vertices(mate).rev().collect();
        if lip.len() != other.len() {
            continue;
        }
        let end = if lip[0] == other[0] { lip.len() - 1 } else { 0 };
        found.push(uv[lip[end] as usize].distance(uv[other[end] as usize]));
    }
    found
}

/// What a piece that pulls by `tight` and has `loose` to spare says.
fn says(tight: f32, loose: f32) -> &'static str {
    use mou_pattern::flatten::checks::{LOOSE_LIMIT, TIGHT_LIMIT, TIGHT_NOTE};
    if f64::from(tight) > TIGHT_LIMIT {
        "tight"
    } else if f64::from(tight) > TIGHT_NOTE {
        "snug"
    } else if f64::from(loose) > LOOSE_LIMIT {
        "loose"
    } else {
        "fine"
    }
}

/// Before and after the settling (M3-T13b): every piece as the build before made it (the
/// files `dump_every_piece` of that build wrote to the directory `MOU_DUMP`: its name, how
/// much it pulls and has to spare, a line per vertex) against the piece as it is now. How
/// far the rim was from where it is now, how wide the mouth of every dart was and is, how
/// much the piece pulled and pulls, what it said and says.
#[test]
#[ignore = "a probe: prints what it finds; needs MOU_DUMP"]
fn before_and_after_the_settling() {
    let Ok(dir) = std::env::var("MOU_DUMP") else {
        println!("no MOU_DUMP");
        return;
    };
    let mut job = FlattenJob::new();
    let mut changed = Vec::new();
    for (k, (what, mesh, pos)) in all_pieces().into_iter().enumerate() {
        let text = std::fs::read_to_string(format!("{dir}/{k}.txt")).expect("a dump");
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some(what.as_str()));
        let mut numbers = lines.next().expect("two numbers").split_whitespace();
        let mut number = || {
            numbers
                .next()
                .expect("a number")
                .parse::<f32>()
                .expect("a number")
        };
        let (tight, loose) = (number(), number());
        let before: Vec<DVec2> = lines
            .map(|line| {
                let mut xy = line
                    .split_whitespace()
                    .map(|n| n.parse::<f64>().expect("a number"));
                DVec2::new(xy.next().expect("x"), xy.next().expect("y"))
            })
            .collect();
        assert_eq!(before.len(), pos.len(), "{what}");
        assert_eq!(job.start(&mesh, &pos, None), Ok(()));
        assert!(job.preview(u32::MAX));
        let preview = job.flat().clone();
        assert!(job.advance(u32::MAX));
        let (flat, stats) = (job.flat().clone(), *job.stats());
        let mouths = |uv: &[DVec2]| {
            dart_mouths(&mesh, uv)
                .iter()
                .map(|m| format!("{m:.1}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let (said, says_now) = (says(tight, loose), says(flat.tight, flat.loose));
        if said != says_now {
            changed.push(format!("{what}: {said} -> {says_now}"));
        }
        println!(
            "{what}: rim {:.2} mm from where it was ({:.2} from the preview); darts [{}] -> \
             [{}] mm; tight/loose {:.2}/{:.2} -> {:.2}/{:.2}; {said} -> {says_now}; {} + {} \
             units; {:?}",
            apart(&flat.uv, &before, &mesh.rim),
            apart(&flat.uv, &preview.uv, &mesh.rim),
            mouths(&before),
            mouths(&flat.uv),
            100.0 * tight,
            100.0 * loose,
            100.0 * flat.tight,
            100.0 * flat.loose,
            stats.iterations,
            stats.settle_units,
            flat.issue,
        );
    }
    println!("what they say changed for: {changed:#?}");
}

/// How many rigid steps are worth taking before the settling (M3-T13b): for a few limits,
/// over every piece, the time to the preview and to the settled pattern, the units of the
/// settling, and how far the preview is from the settled rim.
#[test]
#[ignore = "a probe: prints what it finds"]
fn how_many_rigid_steps_before_the_settling() {
    let pieces = all_pieces();
    let mut job = FlattenJob::new();
    for most in [1, 3, 5, 10, 20, 30, 40, 60, 100] {
        let (mut shown, mut whole, mut units, mut steps) = (0.0, 0.0, 0, 0);
        let (mut away, mut unsettled) = (0.0f64, 0);
        let mut slowest = 0.0f64;
        for (_, mesh, pos) in &pieces {
            job.set_step_limits(Some((most, 1e-3)));
            // The least of three runs: the machine does other things.
            let mut best = [f64::INFINITY; 2];
            for _ in 0..3 {
                let clock = std::time::Instant::now();
                assert_eq!(job.start(mesh, pos, None), Ok(()));
                assert!(job.preview(u32::MAX));
                best[0] = best[0].min(clock.elapsed().as_secs_f64() * 1e3);
                let preview = job.flat().clone();
                assert!(job.advance(u32::MAX));
                best[1] = best[1].min(clock.elapsed().as_secs_f64() * 1e3);
                away = away.max(apart(&preview.uv, &job.flat().uv, &mesh.rim));
            }
            shown += best[0];
            whole += best[1];
            slowest = slowest.max(best[1]);
            units += job.stats().settle_units;
            steps += job.stats().iterations;
            unsettled += usize::from(!job.stats().settled);
        }
        job.set_step_limits(None);
        println!(
            "at most {most} steps: {steps} steps and {units} units over {} pieces; previews \
             {shown:.1} ms, settled {whole:.1} ms in all (slowest piece {slowest:.2} ms); the \
             previews up to {away:.2} mm from the settled rim; {unsettled} not settled",
            pieces.len()
        );
    }
}

/// `line` as `n` points at equal steps of arc length.
fn resampled(line: &[DVec2], n: usize) -> Vec<DVec2> {
    let total: f64 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut out = Vec::with_capacity(n);
    let (mut seg, mut before) = (0, 0.0);
    for k in 0..n {
        let target = total * k as f64 / (n - 1) as f64;
        while seg + 2 < line.len() && before + line[seg].distance(line[seg + 1]) < target {
            before += line[seg].distance(line[seg + 1]);
            seg += 1;
        }
        let len = line[seg].distance(line[seg + 1]).max(f64::MIN_POSITIVE);
        out.push(line[seg].lerp(line[seg + 1], ((target - before) / len).clamp(0.0, 1.0)));
    }
    out
}

/// How far the closed line `b` is from the closed line `a` once it is laid on it as a rigid
/// piece: both taken at equal steps of arc length from their first point (they are as long
/// as each other: the rim is true in both), the farthest pair, mm.
fn outline_apart(a: &[DVec2], b: &[DVec2]) -> f64 {
    const N: usize = 4000;
    let (ra, rb) = (resampled(a, N), resampled(b, N));
    let centre = |l: &[DVec2]| l.iter().sum::<DVec2>() / l.len() as f64;
    let (ca, cb) = (centre(&ra), centre(&rb));
    let mut turn = DVec2::ZERO;
    for (p, q) in rb.iter().zip(&ra) {
        let (p, q) = (*p - cb, *q - ca);
        turn += DVec2::new(p.dot(q), p.perp_dot(q));
    }
    let turn = turn.try_normalize().unwrap_or(DVec2::X);
    rb.iter()
        .zip(&ra)
        .map(|(p, q)| {
            let p = *p - cb;
            (ca + DVec2::new(turn.x * p.x - turn.y * p.y, turn.x * p.y + turn.y * p.x)).distance(*q)
        })
        .fold(0.0, f64::max)
}

/// How far the patterns of the reference garments at 44 are from the ones that were printed
/// for the trial in fabric of M2 (`out/prove/M2/`, outside git; or the folder `MOU_TRIAL`):
/// per piece, the seam line of the A0 print now against the one in the file, laid on it as
/// a rigid piece. What the settling changes in what the user has cut.
#[test]
#[ignore = "a probe: prints what it finds; the trial files of M2 are outside git"]
fn against_the_trial_prints_of_m2() {
    use mou_core::{Command, Mode, Paper};
    let folder = std::env::var("MOU_TRIAL").map_or_else(
        |_| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/prove/M2"),
        std::path::PathBuf::from,
    );
    if !folder.is_dir() {
        println!("no {}", folder.display());
        return;
    }
    for garment in Garment::ALL {
        let path = golden_dir().join(garment.dir()).join("project.json");
        let doc: Document = serde_json::from_str(&std::fs::read_to_string(path).expect("a file"))
            .expect("a document");
        let mut engine = Engine::new();
        replay(&mut engine, &doc);
        make_golden::replay_edges(&mut engine, &doc);
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        garments::settle(&mut engine);
        engine.submit(Command::ExportPdf {
            paper: Paper::A0,
            title: None,
            sizes: Box::default(),
        });
        engine.process();
        let now = pdf_read::read(&engine.take_export());
        let file = folder.join(format!("{}-a0.pdf", garment.dir()));
        let Ok(bytes) = std::fs::read(&file) else {
            println!("{}: no file", file.display());
            continue;
        };
        let then = pdf_read::read(&bytes);
        let seams = |pdf: &pdf_read::Pdf| -> Vec<Vec<DVec2>> {
            pdf.pages
                .iter()
                .flat_map(|page| {
                    page.paths
                        .iter()
                        .filter(|p| p.is_seam())
                        .map(|p| p.pts.clone())
                })
                .collect()
        };
        let length = |line: &[DVec2]| line.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>();
        let (now, then) = (seams(&now), seams(&then));
        println!(
            "{}: {} seam lines now, {} then",
            garment.dir(),
            now.len(),
            then.len()
        );
        for line in &now {
            // The same piece: the one as long.
            let Some(old) = then.iter().min_by(|a, b| {
                (length(a) - length(line))
                    .abs()
                    .total_cmp(&(length(b) - length(line)).abs())
            }) else {
                continue;
            };
            println!(
                "    a seam line of {:.1} mm ({:.1} then, {} and {} points): {:.2} mm from the one \
                 that was printed",
                length(line),
                length(old),
                line.len(),
                old.len(),
                outline_apart(old, line)
            );
        }
    }
}

/// Writes the flattening of every piece, as this build makes it, to the directory named by
/// `MOU_DUMP`: one file per piece, its name, how much it pulls and has to spare, then a line
/// per vertex. What `before_and_after_the_settling` of a later build reads.
#[test]
#[ignore = "writes files; needs MOU_DUMP"]
fn dump_every_piece() {
    let Ok(dir) = std::env::var("MOU_DUMP") else {
        println!("no MOU_DUMP");
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("a directory");
    let mut job = FlattenJob::new();
    for (k, (what, mesh, pos)) in all_pieces().into_iter().enumerate() {
        assert_eq!(job.start(&mesh, &pos, None), Ok(()), "{what}");
        assert!(job.advance(u32::MAX), "{what}");
        let flat = job.flat();
        let mut text = format!("{what}\n{} {} {:?}\n", flat.tight, flat.loose, flat.issue);
        for p in &flat.uv {
            writeln!(text, "{:?} {:?}", p.x, p.y).expect("a string");
        }
        std::fs::write(dir.join(format!("{k}.txt")), text).expect("a file");
    }
}
