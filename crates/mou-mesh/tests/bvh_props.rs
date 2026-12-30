//! Property tests of the BVH: the tree is well formed, and every query gives
//! exactly what a loop over all the faces gives, on a freshly built tree and on
//! one refitted after a deformation (mild, wild, collapsed or with non-finite
//! positions).
//!
//! The oracle uses the same triangle tests of `mou-math` and the same order
//! (distance, then face id), so the comparisons are exact: any difference is a
//! box that was pruned when it should not have been.

// Exact comparisons are the point; a, b, c, p, q, t, w are the usual names.
#![allow(clippy::float_cmp, clippy::many_single_char_names)]

use glam::Vec3A;
use mou_math::{Aabb, Ray, closest_point_on_triangle, ray_triangle};
use mou_mesh::bvh::ray_face;
use mou_mesh::shapes::{self, CUBE_SIDE_MM, GRID_CELL_MM, ICOSPHERE_RADIUS_MM, Shape};
use mou_mesh::{Bvh, ClosestHit, FaceId, RayHit, SurfacePoint, Topology};
use proptest::prelude::*;

/// Slack, in mm, on distances compared with a closed-form answer.
const KNOWN_TOL_MM: f32 = 1e-3;

/// Half side, in mm, of the cube the random query points are drawn from: it
/// holds every test shape with room around it.
const QUERY_HALF_SIDE_MM: f32 = 800.0;

// ---------------------------------------------------------------------------
// Deterministic pseudo-random numbers
// ---------------------------------------------------------------------------
//
// The queries and the deformations are derived from one `u64` seed drawn by
// proptest, instead of float range strategies: those trip a debug assertion
// of proptest 1.12 once in a million samples (docs/plans/M1-note.md), and a
// seed keeps the failing case small to print.

/// `SplitMix64` (Steele, Lea, Flood 2014).
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform over the multiples of 2^-24 in `[0, 1)`.
    #[allow(clippy::cast_precision_loss)]
    fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1_u32 << 24) as f32
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }

    #[allow(clippy::cast_possible_truncation)]
    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    #[allow(clippy::cast_possible_truncation)]
    fn below_u32(&mut self, n: u32) -> u32 {
        (self.next_u64() % u64::from(n)) as u32
    }

    fn vec3(&mut self, half_side: f32) -> Vec3A {
        Vec3A::new(
            self.range(-half_side, half_side),
            self.range(-half_side, half_side),
            self.range(-half_side, half_side),
        )
    }
}

// ---------------------------------------------------------------------------
// Oracles
// ---------------------------------------------------------------------------

fn finite_face(topo: &Topology, pos: &[Vec3A], f: FaceId) -> Option<[Vec3A; 3]> {
    topo.face_positions(f, pos)
        .filter(|tri| tri.iter().all(|p| p.is_finite()))
}

fn faces(topo: &Topology) -> impl Iterator<Item = FaceId> {
    (0..topo.face_count()).map(FaceId)
}

fn brute_raycast(topo: &Topology, pos: &[Vec3A], ray: &Ray, t_max: f32) -> Option<RayHit> {
    brute_raycast_with(topo, pos, ray, t_max, ray_triangle)
}

/// A ray-triangle test: distance and barycentric coordinates of the hit.
type RayTest = fn(&Ray, Vec3A, Vec3A, Vec3A) -> Option<(f32, [f32; 3])>;

/// `test` is `mou_math::ray_triangle` on meshes with real triangles: the BVH
/// must then agree with a search that knows nothing about it. On collapsed
/// meshes it is `bvh::ray_face`, which drops the meaningless hits of
/// triangles degenerate to within rounding.
fn brute_raycast_with(
    topo: &Topology,
    pos: &[Vec3A],
    ray: &Ray,
    t_max: f32,
    test: RayTest,
) -> Option<RayHit> {
    let mut best: Option<(f32, FaceId, [f32; 3])> = None;
    for f in faces(topo) {
        let Some([a, b, c]) = finite_face(topo, pos, f) else {
            continue;
        };
        let Some((t, w)) = test(ray, a, b, c) else {
            continue;
        };
        // Faces come in increasing id: `<` keeps the lowest id among equals.
        if t <= t_max && best.is_none_or(|(bt, ..)| t < bt) {
            best = Some((t, f, w));
        }
    }
    best.map(|(t, face, w)| {
        let [a, b, c] = finite_face(topo, pos, face).expect("the face was hit");
        RayHit {
            point: SurfacePoint {
                face,
                uv: [w[1], w[2]],
            }
            .canonical(),
            t,
            front_facing: (b - a).cross(c - a).dot(ray.dir) < 0.0,
        }
    })
}

fn brute_closest(
    topo: &Topology,
    pos: &[Vec3A],
    p: Vec3A,
    max_dist: f32,
    mut accept: impl FnMut(FaceId) -> bool,
) -> Option<ClosestHit> {
    let mut best: Option<(f32, FaceId, Vec3A, [f32; 3])> = None;
    for f in faces(topo) {
        let Some([a, b, c]) = finite_face(topo, pos, f) else {
            continue;
        };
        if !accept(f) {
            continue;
        }
        let (q, w) = closest_point_on_triangle(p, a, b, c);
        let d2 = (p - q).length_squared();
        if d2 <= max_dist * max_dist && best.is_none_or(|(bd, ..)| d2 < bd) {
            best = Some((d2, f, q, w));
        }
    }
    best.map(|(d2, face, position, w)| ClosestHit {
        point: SurfacePoint {
            face,
            uv: [w[1], w[2]],
        }
        .canonical(),
        position,
        dist: d2.sqrt(),
    })
}

/// Asserts the structure of the tree from its public arrays: layout of the
/// module docs, every face in exactly one leaf, and every box exactly the
/// union of what it holds (so each node contains its children, and a refit
/// leaves no slack).
fn assert_well_formed(bvh: &Bvh, topo: &Topology, pos: &[Vec3A]) {
    let nodes = bvh.nodes();
    let order = bvh.faces();
    let face_count = topo.face_count() as usize;
    assert_eq!(order.len(), face_count);
    if face_count == 0 {
        assert_eq!(nodes, []);
        return;
    }
    assert!(nodes.len() < 2 * face_count, "{} nodes", nodes.len());

    let face_box = |f: u32| {
        finite_face(topo, pos, FaceId(f)).map_or(Aabb::EMPTY, |tri| Aabb::from_points(&tri))
    };
    let mut seen_face = vec![false; face_count];
    let mut seen_node = vec![false; nodes.len()];
    let mut deepest = 0;
    let mut stack = vec![(0_usize, 0_u32)];
    while let Some((i, depth)) = stack.pop() {
        assert!(!seen_node[i], "node {i} reached twice");
        seen_node[i] = true;
        deepest = deepest.max(depth);
        let node = &nodes[i];
        let first = node.left_first as usize;
        let expected = if node.is_leaf() {
            assert!(node.count <= Bvh::MAX_LEAF_FACES, "leaf of {}", node.count);
            let mut b = Aabb::EMPTY;
            for &f in &order[first..first + node.count as usize] {
                assert!(!seen_face[f as usize], "face {f} in two leaves");
                seen_face[f as usize] = true;
                b = b.union(face_box(f));
            }
            b
        } else {
            assert!(first > i && first + 1 < nodes.len(), "children of {i}");
            stack.push((first, depth + 1));
            stack.push((first + 1, depth + 1));
            let (l, r) = (nodes[first].aabb(), nodes[first + 1].aabb());
            for child in [l, r] {
                if !child.is_empty() {
                    let inside = node.aabb().min.cmple(child.min).all()
                        && node.aabb().max.cmpge(child.max).all();
                    assert!(inside, "node {i} does not contain a child");
                }
            }
            l.union(r)
        };
        assert_eq!(node.aabb(), expected, "box of node {i}");
    }
    assert!(seen_face.iter().all(|&s| s), "a face is in no leaf");
    assert!(seen_node.iter().all(|&s| s), "a node is unreachable");
    assert!(deepest <= Bvh::MAX_DEPTH);
    assert_eq!(bvh.depth(), deepest);
    assert_eq!(bvh.bounds(), nodes[0].aabb());
}

// ---------------------------------------------------------------------------
// Shapes, deformations and queries
// ---------------------------------------------------------------------------

fn shape_strategy() -> impl Strategy<Value = Shape> {
    prop_oneof![
        (1_u32..=6).prop_map(shapes::icosphere),
        (3_u32..=12, 3_u32..=10).prop_map(|(n, m)| shapes::torus(n, m)),
        (1_u32..=12, 1_u32..=12).prop_map(|(nx, ny)| shapes::grid(nx, ny)),
        Just(shapes::cube()),
    ]
}

#[derive(Debug, Clone, Copy)]
enum Deform {
    /// What a change of size does: stretch per axis and a few mm of noise.
    Mild,
    /// Every vertex anywhere: the tree of the old shape is as bad as it gets.
    Scramble,
    /// Everything on one line: all faces degenerate.
    Line,
    /// Everything on one point.
    Point,
    /// Mild, with NaN and infinities in a tenth of the vertices.
    NonFinite,
    /// Mild, at coordinates near the top of the `f32` range.
    Huge,
}

fn deform_strategy() -> impl Strategy<Value = Deform> {
    prop_oneof![
        4 => Just(Deform::Mild),
        3 => Just(Deform::Scramble),
        1 => Just(Deform::Line),
        1 => Just(Deform::Point),
        2 => Just(Deform::NonFinite),
        1 => Just(Deform::Huge),
    ]
}

fn deform(pos: &mut [Vec3A], kind: Deform, rng: &mut Rng) {
    let stretch = Vec3A::new(
        rng.range(0.6, 1.6),
        rng.range(0.6, 1.6),
        rng.range(0.6, 1.6),
    );
    let axis = rng.vec3(1.0);
    for p in pos {
        let mild = *p * stretch + rng.vec3(3.0);
        *p = match kind {
            Deform::Mild => mild,
            Deform::Scramble => rng.vec3(400.0),
            Deform::Line => axis * rng.range(-300.0, 300.0),
            Deform::Point => axis * 100.0,
            Deform::NonFinite => match rng.below(30) {
                0 => Vec3A::NAN,
                1 => mild.with_x(f32::INFINITY),
                2 => mild.with_z(f32::NEG_INFINITY),
                _ => mild,
            },
            Deform::Huge => mild * 1e35,
        };
    }
}

/// A point of the mesh: a vertex, a point of an edge or a point of a face.
fn point_on_mesh(topo: &Topology, pos: &[Vec3A], rng: &mut Rng) -> Vec3A {
    let f = FaceId(rng.below_u32(topo.face_count()));
    let [a, b, c] = topo.face_positions(f, pos).expect("face of the topology");
    match rng.below(3) {
        0 => a,
        1 => a.lerp(b, rng.unit()),
        _ => {
            let (u, v) = (rng.unit(), rng.unit());
            let (u, v) = if u + v > 1.0 {
                (1.0 - u, 1.0 - v)
            } else {
                (u, v)
            };
            a + (b - a) * u + (c - a) * v
        }
    }
}

fn random_ray(topo: &Topology, pos: &[Vec3A], rng: &mut Rng) -> (Ray, f32) {
    let origin = match rng.below(4) {
        // On the surface itself: hits at t = 0.
        0 => point_on_mesh(topo, pos, rng),
        _ => rng.vec3(QUERY_HALF_SIDE_MM),
    };
    let dir = match rng.below(4) {
        // Parallel to an axis or to a coordinate plane.
        0 => [Vec3A::X, Vec3A::NEG_Y, Vec3A::Z][rng.below(3)],
        1 => rng.vec3(1.0).with_y(0.0),
        // Through a vertex, an edge or a face.
        _ => point_on_mesh(topo, pos, rng) - origin,
    };
    let t_max = match rng.below(4) {
        0 => rng.range(0.0, 2.0 * QUERY_HALF_SIDE_MM),
        _ => f32::INFINITY,
    };
    (Ray::new(origin, dir), t_max)
}

fn random_point(topo: &Topology, pos: &[Vec3A], rng: &mut Rng) -> (Vec3A, f32) {
    let p = match rng.below(4) {
        0 => rng.vec3(QUERY_HALF_SIDE_MM),
        // On a vertex, an edge or a face: several faces at distance zero.
        1 => point_on_mesh(topo, pos, rng),
        // Near the surface, as when a spline sample is projected back.
        _ => point_on_mesh(topo, pos, rng) + rng.vec3(5.0),
    };
    let max_dist = match rng.below(4) {
        0 => rng.range(0.0, 300.0),
        1 => rng.range(0.0, 5.0),
        _ => f32::INFINITY,
    };
    (p, max_dist)
}

/// Compares both queries with the oracles on `queries` random inputs.
fn assert_queries_match(
    bvh: &Bvh,
    topo: &Topology,
    pos: &[Vec3A],
    rng: &mut Rng,
    queries: usize,
    degenerate: bool,
) -> Result<(), TestCaseError> {
    let test: RayTest = if degenerate { ray_face } else { ray_triangle };
    for _ in 0..queries {
        // Non-finite positions make the sampled points non-finite too: such
        // queries must return nothing, like the oracle's.
        let (ray, t_max) = random_ray(topo, pos, rng);
        let expected = if ray.origin.is_finite() {
            brute_raycast_with(topo, pos, &ray, t_max, test)
        } else {
            None
        };
        prop_assert_eq!(
            bvh.raycast(topo, pos, &ray, t_max),
            expected,
            "ray {:?}, t_max {}",
            ray,
            t_max
        );

        let (p, max_dist) = random_point(topo, pos, rng);
        let modulus = rng.below_u32(4) + 1;
        let filters: [&dyn Fn(FaceId) -> bool; 3] = [
            &|_| true,
            &|f: FaceId| !f.0.is_multiple_of(modulus),
            &|_| false,
        ];
        for (i, accept) in filters.into_iter().enumerate() {
            let expected = if p.is_finite() {
                brute_closest(topo, pos, p, max_dist, accept)
            } else {
                None
            };
            let got = bvh.closest_point(topo, pos, p, max_dist, accept);
            prop_assert_eq!(
                got,
                expected,
                "point {:?}, max_dist {}, filter {}",
                p,
                max_dist,
                i
            );
            if let Some(hit) = got {
                prop_assert!(accept(hit.point.face) && hit.dist <= max_dist);
                prop_assert!(hit.point.is_canonical());
            }
        }
    }
    Ok(())
}

proptest! {
    /// Structure and both queries, after `build` and after a deformation
    /// followed by `refit`; the refitted tree must also answer exactly like
    /// one rebuilt from scratch.
    #[test]
    fn queries_match_exhaustive_search(
        shape in shape_strategy(),
        kind in deform_strategy(),
        seed in any::<u64>(),
    ) {
        let Shape { topology: topo, mut positions } = shape;
        let mut rng = Rng(seed);

        let mut bvh = Bvh::build(&topo, &positions);
        assert_well_formed(&bvh, &topo, &positions);
        assert_queries_match(&bvh, &topo, &positions, &mut rng, 12, false)?;

        let order_before = bvh.faces().to_vec();
        deform(&mut positions, kind, &mut rng);
        bvh.refit(&topo, &positions);
        prop_assert_eq!(bvh.faces(), &order_before[..], "refit must keep the tree");
        assert_well_formed(&bvh, &topo, &positions);
        let degenerate = matches!(kind, Deform::Line | Deform::Point);
        assert_queries_match(&bvh, &topo, &positions, &mut rng, 12, degenerate)?;

        // A tree built on the deformed shape (also from bad positions).
        let rebuilt = Bvh::build(&topo, &positions);
        assert_well_formed(&rebuilt, &topo, &positions);
        prop_assert_eq!(rebuilt.bounds(), bvh.bounds());
        assert_queries_match(&rebuilt, &topo, &positions, &mut rng, 6, degenerate)?;

        // And back: a tree built on non-finite or collapsed positions works
        // once a refit gives it good ones.
        let neutral = spread_out(&mut positions, &mut rng);
        let mut recovered = rebuilt;
        recovered.refit(&topo, neutral);
        assert_well_formed(&recovered, &topo, neutral);
        assert_queries_match(&recovered, &topo, neutral, &mut rng, 6, false)?;
    }

    /// Building is deterministic, and refitting to the same positions is the identity.
    #[test]
    fn build_is_deterministic_and_refit_idempotent(shape in shape_strategy(), seed in any::<u64>()) {
        let Shape { topology: topo, mut positions } = shape;
        deform(&mut positions, Deform::Mild, &mut Rng(seed));
        let a = Bvh::build(&topo, &positions);
        let mut b = Bvh::build(&topo, &positions);
        prop_assert_eq!(&a, &b);
        b.refit(&topo, &positions);
        prop_assert_eq!(&a, &b);
    }
}

/// Overwrites the positions with finite, spread out ones and returns them.
fn spread_out<'a>(positions: &'a mut [Vec3A], rng: &mut Rng) -> &'a [Vec3A] {
    for p in positions.iter_mut() {
        *p = rng.vec3(300.0);
    }
    positions
}

// ---------------------------------------------------------------------------
// Degenerate inputs
// ---------------------------------------------------------------------------

#[test]
fn empty_mesh_has_an_empty_tree() {
    let topo = Topology::from_triangles(0, &[]).expect("the empty mesh is valid");
    let mut bvh = Bvh::build(&topo, &[]);
    bvh.refit(&topo, &[]);
    assert!(bvh.nodes().is_empty() && bvh.bounds().is_empty());
    assert_eq!(bvh.depth(), 0);
    let ray = Ray::new(Vec3A::ZERO, Vec3A::X);
    assert_eq!(bvh.raycast(&topo, &[], &ray, f32::INFINITY), None);
    assert_eq!(
        bvh.closest_point(&topo, &[], Vec3A::ZERO, f32::INFINITY, |_| true),
        None
    );
}

#[test]
fn degenerate_queries_return_nothing() {
    let Shape {
        topology: topo,
        positions: pos,
    } = shapes::cube();
    let bvh = Bvh::build(&topo, &pos);
    let inside = Vec3A::ZERO;
    let rays = [
        Ray {
            origin: inside,
            dir: Vec3A::ZERO,
        },
        Ray {
            origin: inside,
            dir: Vec3A::NAN,
        },
        Ray {
            origin: Vec3A::NAN,
            dir: Vec3A::X,
        },
        Ray {
            origin: Vec3A::splat(f32::INFINITY),
            dir: Vec3A::X,
        },
        Ray {
            origin: inside,
            dir: Vec3A::new(f32::INFINITY, 0.0, 0.0),
        },
    ];
    for ray in rays {
        assert_eq!(bvh.raycast(&topo, &pos, &ray, f32::INFINITY), None);
    }
    let ok = Ray::new(inside, Vec3A::X);
    assert!(bvh.raycast(&topo, &pos, &ok, f32::INFINITY).is_some());
    for t_max in [-1.0, f32::NAN, f32::NEG_INFINITY] {
        assert_eq!(bvh.raycast(&topo, &pos, &ok, t_max), None);
    }

    let all = |_| true;
    for p in [Vec3A::NAN, Vec3A::splat(f32::INFINITY)] {
        assert_eq!(bvh.closest_point(&topo, &pos, p, f32::INFINITY, all), None);
    }
    for max_dist in [-1.0, f32::NAN] {
        assert_eq!(bvh.closest_point(&topo, &pos, inside, max_dist, all), None);
    }
}

/// Positions shorter than the topology, or a topology that is not the one the
/// tree was built on: wrong answers are fine, panics are not.
#[test]
fn mismatched_inputs_do_not_panic() {
    let big = shapes::icosphere(4);
    let small = shapes::cube();
    let mut bvh = Bvh::build(&big.topology, &big.positions);
    let ray = Ray::new(Vec3A::new(0.0, 0.0, 900.0), Vec3A::NEG_Z);
    let p = Vec3A::new(10.0, 20.0, 400.0);

    let short = &big.positions[..big.positions.len() / 2];
    let _ = bvh.raycast(&big.topology, short, &ray, f32::INFINITY);
    let _ = bvh.closest_point(&big.topology, short, p, f32::INFINITY, |_| true);
    let _ = bvh.raycast(&small.topology, &small.positions, &ray, f32::INFINITY);
    let _ = bvh.closest_point(&small.topology, &small.positions, p, f32::INFINITY, |_| {
        true
    });

    bvh.refit(&big.topology, short);
    assert_well_formed(&bvh, &big.topology, short);
    bvh.refit(&small.topology, &small.positions);
    let _ = bvh.raycast(&small.topology, &small.positions, &ray, f32::INFINITY);
    let _ = Bvh::build(&big.topology, short);
    let _ = Bvh::build(&big.topology, &[]);
}

// ---------------------------------------------------------------------------
// Rays exactly through vertices and edges
// ---------------------------------------------------------------------------

/// On the flat grid the vertices are at multiples of the cell: rays along -z
/// through vertices, through the middle of straight edges and of diagonals
/// are exact in `f32`. None may slip between two faces, and the BVH must agree
/// with the exhaustive search on which face gets the hit.
#[test]
fn rays_through_grid_vertices_and_edges_always_hit() {
    let Shape {
        topology: topo,
        positions: pos,
    } = shapes::grid(9, 7);
    let bvh = Bvh::build(&topo, &pos);
    let height = 50.0;
    let mut count = 0;
    // Half-cell steps: vertices, edge midpoints and cell centres (on the diagonal).
    for i in 0..=18_u8 {
        for j in 0..=14_u8 {
            let x = f32::from(i) * 0.5 * GRID_CELL_MM;
            let y = f32::from(j) * 0.5 * GRID_CELL_MM;
            let ray = Ray::new(Vec3A::new(x, y, height), Vec3A::NEG_Z);
            let hit = bvh
                .raycast(&topo, &pos, &ray, f32::INFINITY)
                .unwrap_or_else(|| panic!("no hit at ({x}, {y})"));
            assert_eq!(Some(hit), brute_raycast(&topo, &pos, &ray, f32::INFINITY));
            assert_eq!(hit.t, height);
            assert!(hit.front_facing, "the grid faces +z");
            assert!(
                hit.point
                    .position(&topo, &pos)
                    .distance(Vec3A::new(x, y, 0.0))
                    < KNOWN_TOL_MM
            );
            // From below the same face is hit from behind.
            let up = Ray::new(Vec3A::new(x, y, -height), Vec3A::Z);
            let back = bvh.raycast(&topo, &pos, &up, f32::INFINITY).expect("hit");
            assert!(!back.front_facing);
            assert_eq!(back.point.face, hit.point.face);
            count += 1;
        }
    }
    assert_eq!(count, 19 * 15);
}

// ---------------------------------------------------------------------------
// Known answers
// ---------------------------------------------------------------------------

#[test]
fn cube_known_answers() {
    let Shape {
        topology: topo,
        positions: pos,
    } = shapes::cube();
    let bvh = Bvh::build(&topo, &pos);
    let half = CUBE_SIDE_MM / 2.0;

    let ray = Ray::new(Vec3A::new(10.0, 20.0, 200.0), Vec3A::NEG_Z);
    let hit = bvh.raycast(&topo, &pos, &ray, f32::INFINITY).expect("hit");
    assert!((hit.t - (200.0 - half)).abs() < KNOWN_TOL_MM);
    assert!(hit.front_facing);
    let at = hit.point.position(&topo, &pos);
    assert!(at.distance(Vec3A::new(10.0, 20.0, half)) < KNOWN_TOL_MM);

    // The limit is inclusive and cuts the search.
    assert!(bvh.raycast(&topo, &pos, &ray, hit.t).is_some());
    assert_eq!(bvh.raycast(&topo, &pos, &ray, hit.t - 1.0), None);

    // From inside: the first face is seen from behind.
    let out = Ray::new(Vec3A::new(10.0, 20.0, 0.0), Vec3A::X);
    let hit = bvh.raycast(&topo, &pos, &out, f32::INFINITY).expect("hit");
    assert!((hit.t - (half - 10.0)).abs() < KNOWN_TOL_MM);
    assert!(!hit.front_facing);

    // Closest point: face, edge and corner regions.
    let cases = [
        (Vec3A::new(10.0, 20.0, 200.0), Vec3A::new(10.0, 20.0, half)),
        (Vec3A::new(10.0, 150.0, 150.0), Vec3A::new(10.0, half, half)),
        (Vec3A::splat(150.0), Vec3A::splat(half)),
        (Vec3A::new(0.0, 10.0, 45.0), Vec3A::new(0.0, 10.0, half)),
    ];
    for (p, expected) in cases {
        let hit = bvh
            .closest_point(&topo, &pos, p, f32::INFINITY, |_| true)
            .expect("no limit");
        assert!(hit.position.distance(expected) < KNOWN_TOL_MM, "{p}");
        assert!((hit.dist - p.distance(expected)).abs() < KNOWN_TOL_MM);
        assert!(hit.point.position(&topo, &pos).distance(expected) < KNOWN_TOL_MM);
        // Inclusive limit, in the squared comparison the function documents.
        let within = bvh.closest_point(&topo, &pos, p, hit.dist * 1.001, |_| true);
        assert_eq!(within, Some(hit));
        let beyond = bvh.closest_point(&topo, &pos, p, hit.dist * 0.999, |_| true);
        assert_eq!(beyond, None);
    }

    // With the +z faces rejected, the point above the cube lands on the rim
    // of a side face.
    let p = Vec3A::new(10.0, 20.0, 200.0);
    let front = |f: FaceId| {
        let [a, b, c] = topo.face_positions(f, &pos).expect("face");
        (b - a).cross(c - a).z > 0.0
    };
    let hit = bvh
        .closest_point(&topo, &pos, p, f32::INFINITY, |f| !front(f))
        .expect("other faces remain");
    assert!(!front(hit.point.face));
    assert!(hit.position.distance(Vec3A::new(10.0, half, half)) < KNOWN_TOL_MM);
}

/// The sphere of the benchmarks: answers within the sag of its facets, tree
/// shape within sane limits, and agreement with the exhaustive search.
#[test]
fn body_sized_sphere() {
    let Shape {
        topology: topo,
        positions: mut pos,
    } = shapes::icosphere(shapes::ICOSPHERE_BODY_SUBDIV);
    let mut bvh = Bvh::build(&topo, &pos);
    assert_well_formed(&bvh, &topo, &pos);
    // A balanced tree of 27,380 faces in leaves of up to four is 13 levels
    // deep; the heuristic should not be far from it.
    assert!(bvh.depth() <= 24, "depth {}", bvh.depth());

    // Edges are about 13 mm long: the facets sag below the sphere by less
    // than 0.1 mm (edge² / 8R, with room for the facet centre).
    let sag = 0.1;
    let radius = ICOSPHERE_RADIUS_MM;
    let mut rng = Rng(7);
    for _ in 0..200 {
        let dir = rng.vec3(1.0).normalize();
        let eye = dir * 2000.0;
        let ray = Ray::new(eye, -dir);
        let hit = bvh.raycast(&topo, &pos, &ray, f32::INFINITY).expect("hit");
        assert!(hit.front_facing);
        assert!(hit.t >= 2000.0 - radius - KNOWN_TOL_MM && hit.t <= 2000.0 - radius + sag);
        assert_eq!(Some(hit), brute_raycast(&topo, &pos, &ray, f32::INFINITY));

        let from_centre = Ray::new(Vec3A::ZERO, dir);
        let hit = bvh
            .raycast(&topo, &pos, &from_centre, f32::INFINITY)
            .expect("hit");
        assert!(!hit.front_facing);
        assert!(hit.t <= radius + KNOWN_TOL_MM && hit.t >= radius - sag);

        let p = dir * rng.range(300.0, 500.0);
        let hit = bvh
            .closest_point(&topo, &pos, p, f32::INFINITY, |_| true)
            .expect("no limit");
        let exact = (p.length() - radius).abs();
        assert!((hit.dist - exact).abs() <= sag + KNOWN_TOL_MM, "{p}");
        assert_eq!(
            Some(hit),
            brute_closest(&topo, &pos, p, f32::INFINITY, |_| true)
        );
    }

    // A change of size, refitted: still exact.
    for p in &mut pos {
        *p *= Vec3A::new(1.3, 0.9, 1.5);
    }
    bvh.refit(&topo, &pos);
    assert_well_formed(&bvh, &topo, &pos);
    for _ in 0..100 {
        let (ray, t_max) = random_ray(&topo, &pos, &mut rng);
        assert_eq!(
            bvh.raycast(&topo, &pos, &ray, t_max),
            brute_raycast(&topo, &pos, &ray, t_max)
        );
        let (p, max_dist) = random_point(&topo, &pos, &mut rng);
        assert_eq!(
            bvh.closest_point(&topo, &pos, p, max_dist, |_| true),
            brute_closest(&topo, &pos, p, max_dist, |_| true)
        );
    }
}
