//! Tests of the mirror map of the body and of its middle line (task M3-T10,
//! decision D48):
//!
//! 1. the map is an involution on vertices and faces, and the mirror of a
//!    face is on the other side;
//! 2. no face is astride the plane, on the neutral body and on the nine
//!    sizes, skin and form;
//! 3. every morph target is its own mirror image and keeps the middle line
//!    on the plane; on the nine sizes, and on bodies with any weights, a
//!    vertex and its twin are mirror images **to the bit**, skin and form,
//!    and the middle line is on the plane `x = 0` to the bit. (Until the
//!    coda of M3-B one target, `HipsCirc`/`Incr`, moved thirteen vertices
//!    of the middle line sideways: `build_body` now repairs the targets.)
//! 4. the middle line is one ring of edges that starts with the centre front
//!    and continues with the centre back of the reference lines;
//! 5. the image of a point: canonical, on the mirror element, at the mirror
//!    place; itself on the middle line; the image of the image is the point
//!    rounded to the lattice, and the point itself from then on;
//! 6. the image of a valid path is a valid path, as long as the original;
//! 7. a mesh that is not its own mirror image has a typed error.
//!
//! The ignored test at the end prints what the report of the task quotes.

#![cfg(feature = "body")]
// Exact comparisons are the point.
#![allow(clippy::float_cmp)]

use std::sync::LazyLock;

use glam::Vec3A;
use mou_math::tol::BARY_SNAP;
use mou_mesh::body::{
    BodyAsset, CentrePart, Fitter, FormStencil, FormWorkspace, MIRROR_MIN_STEPS, MIRROR_STEPS,
    MirrorError, MirrorMap, MorphWeights, RefLineKey, SIZES_IT, Side, TargetAxis, WEIGHT_LIMITS,
    apply_form, apply_morph,
};
use mou_mesh::{
    EdgeId, FaceId, HalfEdgeId, Location, PathPoint, SurfacePath, SurfacePoint, Topology, VertexId,
};
use proptest::prelude::*;

/// The asset under version control.
const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

static BODY: LazyLock<BodyAsset> =
    LazyLock::new(|| BodyAsset::decode(ASSET).expect("the versioned asset decodes"));

static MIRROR: LazyLock<MirrorMap> =
    LazyLock::new(|| MirrorMap::new(&BODY).expect("the body is its own mirror image"));

/// The nine sizes, each as the skin and as the form at full amount.
static SIZES: LazyLock<Vec<(u32, [Vec<Vec3A>; 2])>> = LazyLock::new(|| {
    let stencil = FormStencil::new(&BODY).expect("the body has a form");
    let mut workspace = FormWorkspace::default();
    let mut fitter = Fitter::new(&BODY);
    let rows = SIZES_IT.iter();
    rows.map(|row| {
        let mut weights = MorphWeights::zero();
        fitter.fit(&row.measurements(), &mut weights);
        let mut skin = vec![Vec3A::NAN; BODY.neutral.len()];
        apply_morph(&BODY, &weights, &mut skin);
        let mut form = vec![Vec3A::NAN; skin.len()];
        apply_form(&stencil, &skin, 1.0, &mut workspace, &mut form);
        (row.size, [skin, form])
    })
    .collect()
});

const SURFACES: [&str; 2] = ["skin", "form"];

/// Three sizes, as indices of `SIZES`, for the tests that take one: the
/// smallest, the default and the largest.
const SOME_SIZES: [usize; 3] = [0, 2, 8];

// ---------------------------------------------------------------------------
// Tolerances. Each says what was measured.
// ---------------------------------------------------------------------------

/// Bodies with weights at random for the test of the symmetry of any body.
const RANDOM_BODIES: usize = 300;

/// How far the image of a point may be from the mirror image of its place,
/// mm, on a body that is its own mirror image to the bit. The lattice moves
/// a point by `2^-24` of a face (nanometres); the rest is the weighted sum
/// in `f32` at 1.5 m from the origin, whose last bit is `1.2e-4` mm.
const PLACE_MM: f32 = 1e-3;

/// How far the image of the image of a point may be from the point, in
/// each barycentric coordinate: the rounding to the lattice (half a step)
/// plus, for a point the lattice pushes back inside its face, the two steps
/// that can take.
const TWICE: f32 = 3.0 / 16_777_216.0;

/// How much the length of the image of a path may differ from the length of
/// the path, mm, on a body that is its own mirror image to the bit: the
/// rounding of the points to the lattice, a few nanometres a point.
const LENGTH_MM: f64 = 1e-4;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn topo() -> &'static Topology {
    &BODY.topology
}

fn reflected(p: Vec3A) -> Vec3A {
    p * Vec3A::new(-1.0, 1.0, 1.0)
}

fn bits(p: SurfacePoint) -> (u32, [u32; 2]) {
    (p.face.0, p.uv.map(f32::to_bits))
}

/// The kind of element a point is on, without the element.
fn kind(p: SurfacePoint) -> u8 {
    match p.location(topo()) {
        Location::Vertex(_) => 0,
        Location::Edge { .. } => 1,
        Location::Face(_) => 2,
    }
}

/// Whether `p` is on the middle line: on one of its vertices or inside one
/// of its edges.
fn on_midline(p: SurfacePoint) -> bool {
    let fixed = |v: VertexId| MIRROR.vertex(v) == v;
    match p.location(topo()) {
        Location::Vertex(v) => fixed(v),
        Location::Edge { edge, .. } => topo().edge_vertices(edge).into_iter().all(fixed),
        Location::Face(_) => false,
    }
}

/// Everything the module promises about the image of one point.
fn check_point(p: SurfacePoint) -> Result<(), TestCaseError> {
    let image = MIRROR.point(p);
    prop_assert!(image.is_canonical(), "{p:?} -> {image:?}");
    prop_assert_eq!(
        Some(image),
        SurfacePoint::new(image.face, image.uv),
        "the form `new` gives"
    );
    prop_assert_eq!(kind(image), kind(p), "{:?} -> {:?}", p, image);

    if on_midline(p) {
        prop_assert_eq!(bits(image), bits(p), "a point of the middle line");
    } else {
        prop_assert_eq!(image.face, MIRROR.face(p.face));
        // The mirror element, not only the mirror face.
        match (p.location(topo()), image.location(topo())) {
            (Location::Vertex(v), Location::Vertex(w)) => prop_assert_eq!(w, MIRROR.vertex(v)),
            (Location::Edge { edge, .. }, Location::Edge { edge: other, .. }) => {
                let twins = topo().edge_vertices(edge).map(|v| MIRROR.vertex(v));
                let [a, b] = topo().edge_vertices(other);
                prop_assert!(twins == [a, b] || twins == [b, a]);
            }
            _ => {}
        }
    }

    // The image of the image: the point on the lattice, close to the point.
    let twice = MIRROR.point(image);
    prop_assert_eq!(bits(twice), bits(MIRROR.settled(p)));
    prop_assert_eq!(twice.face, p.face);
    for (a, b) in twice.uv.into_iter().zip(p.uv) {
        prop_assert!((a - b).abs() <= TWICE, "{p:?} -> {image:?} -> {twice:?}");
    }
    // From there on, an involution to the bit.
    prop_assert_eq!(bits(MIRROR.point(twice)), bits(image), "{:?}", p);
    prop_assert_eq!(bits(MIRROR.settled(twice)), bits(twice), "{:?}", p);

    // The mirror place, on a size and on its form.
    for size in [SOME_SIZES[(p.face.0 % 2) as usize], SOME_SIZES[2]] {
        for pos in &SIZES[size].1 {
            let apart = image
                .position(topo(), pos)
                .distance(reflected(p.position(topo(), pos)));
            prop_assert!(apart <= PLACE_MM, "{p:?} -> {image:?}: {apart} mm");
        }
    }
    Ok(())
}

/// A canonical point from two coordinates that may be anything.
fn point_at(face: u32, uv: [f32; 2]) -> SurfacePoint {
    SurfacePoint {
        face: FaceId(face % topo().face_count()),
        uv,
    }
    .canonical()
}

/// Barycentric coordinates where the rounding decides: at and beside zero,
/// the snap, the least weight of the lattice, a half, one.
fn sharp() -> impl Strategy<Value = f32> {
    #[allow(clippy::cast_precision_loss)]
    let least = MIRROR_MIN_STEPS as f32 / MIRROR_STEPS as f32;
    let base = prop::sample::select(vec![
        0.0,
        BARY_SNAP,
        least,
        2.0 * BARY_SNAP,
        0.25,
        1.0 / 3.0,
        0.5,
        0.5 - BARY_SNAP,
        1.0 - BARY_SNAP,
        1.0 - least,
        1.0,
    ]);
    (base, -3_i32..=3).prop_map(|(x, ulps)| {
        let moved = x.to_bits().saturating_add_signed(ulps);
        if x == 0.0 { x } else { f32::from_bits(moved) }
    })
}

fn coordinate() -> impl Strategy<Value = f32> {
    prop_oneof![
        3 => 0.0_f32..=1.0,
        2 => sharp(),
        // Small weights, with all their bits: what the lattice cannot keep.
        1 => 1e-4_f32..1e-2,
    ]
}

/// A point of the body: inside a face, on a side, next to a corner.
fn any_point() -> impl Strategy<Value = SurfacePoint> {
    let inside =
        (any::<u32>(), coordinate(), coordinate()).prop_map(|(f, u, v)| point_at(f, [u, v]));
    // On the side opposite to corner 0: `u + v = 1`, less a few bits.
    let slanted = (any::<u32>(), coordinate(), -3_i32..=3).prop_map(|(f, v, ulps)| {
        let u = f32::from_bits((1.0 - v).to_bits().saturating_add_signed(ulps));
        point_at(f, [u, v])
    });
    let side = (any::<u32>(), 0..3_u32, coordinate()).prop_map(|(f, corner, s)| {
        let face = f % topo().face_count();
        SurfacePoint::on_halfedge(HalfEdgeId(3 * face + corner), s)
    });
    prop_oneof![3 => inside, 1 => slanted, 2 => side]
}

/// A point of the middle line: on a vertex of it or inside an edge of it,
/// seen from either of the two faces beside the edge.
fn midline_point() -> impl Strategy<Value = SurfacePoint> {
    let point =
        (any::<prop::sample::Index>(), any::<bool>(), coordinate()).prop_map(|(i, other, s)| {
            let ring = MIRROR.midline();
            let i = i.index(ring.len());
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let h = topo()
                .outgoing(a)
                .find(|&h| topo().dest(h) == b)
                .expect("two consecutive vertices of the ring share an edge");
            let h = if other {
                topo().twin(h).expect("the body is closed")
            } else {
                h
            };
            SurfacePoint::on_halfedge(h, s)
        });
    // `on_halfedge` leaves its edge for a parameter a few bits under the
    // snap, from corner 1: `[1 - s, s]` loses `s` and keeps `1 - s`, whose
    // distance from 1 rounds to just above the snap. Not a point of the
    // middle line, and not the business of this test.
    point.prop_filter("on_halfedge left the edge", |&p| on_midline(p))
}

/// A path that crosses `steps` faces of the body from the face `start`:
/// through a point of an edge (or a vertex) into the next face, with a point
/// inside a face now and then. `None` if the walk repeats a point.
fn walk(start: u32, steps: &[(u8, f32, Option<[f32; 2]>)]) -> Option<SurfacePath> {
    let topo = topo();
    let mut face = FaceId(start % topo.face_count());
    let mut path = SurfacePath::new();
    for &(corner, s, inside) in steps {
        if let Some(uv) = inside {
            let p = SurfacePoint { face, uv }.canonical();
            path.points.push(PathPoint::from_surface_point(topo, p));
        }
        let h = topo.halfedge(face, corner % 3);
        let crossing = SurfacePoint::on_halfedge(h, s);
        path.points
            .push(PathPoint::from_surface_point(topo, crossing));
        face = topo.twin(h)?.face();
    }
    path.validate(topo).is_ok().then_some(path)
}

fn any_path() -> impl Strategy<Value = SurfacePath> {
    let inside = prop::option::of((0.05_f32..0.45, 0.05_f32..0.45).prop_map(|(u, v)| [u, v]));
    let step = (0..3_u8, coordinate(), inside);
    (any::<u32>(), prop::collection::vec(step, 1..40))
        .prop_filter_map("the walk repeats a point", |(start, steps)| {
            walk(start, &steps)
        })
}

// ---------------------------------------------------------------------------
// 1. Vertices and faces
// ---------------------------------------------------------------------------

#[test]
fn the_map_is_an_involution_on_vertices_and_faces() {
    let topo = topo();
    for v in (0..topo.vertex_count()).map(VertexId) {
        let twin = MIRROR.vertex(v);
        assert_eq!(MIRROR.vertex(twin), v);
        assert_eq!(
            BODY.neutral[twin.index()],
            reflected(BODY.neutral[v.index()])
        );
    }
    let (mut left, mut right) = (0, 0);
    for f in (0..topo.face_count()).map(FaceId) {
        let image = MIRROR.face(f);
        assert_ne!(image, f);
        assert_eq!(MIRROR.face(image), f);
        assert_ne!(MIRROR.side(image), MIRROR.side(f));
        match MIRROR.side(f) {
            Side::Left => left += 1,
            Side::Right => right += 1,
        }
        // The same vertices, turned over.
        let twins = topo.face_vertices(f).map(|v| MIRROR.vertex(v));
        let [a, b, c] = topo.face_vertices(image);
        let turned = [[a, c, b], [c, b, a], [b, a, c]];
        assert!(turned.contains(&twins), "face {f:?}");
        // The two faces of a source quad are on the same side.
        let quad = |f: FaceId| BODY.quad_of_face[f.index()];
        if f.0 > 0 && quad(f) == quad(FaceId(f.0 - 1)) {
            assert_eq!(MIRROR.side(f), MIRROR.side(FaceId(f.0 - 1)));
        }
    }
    assert_eq!(left, right);
    assert_eq!(left + right, topo.face_count());
}

#[test]
fn ids_that_are_not_in_the_mesh_come_back_as_they_are() {
    let topo = topo();
    let far = u32::MAX - 7;
    assert_eq!(MIRROR.vertex(VertexId(far)), VertexId(far));
    assert_eq!(MIRROR.face(FaceId(far)), FaceId(far));
    assert_eq!(MIRROR.side(FaceId(far)), Side::Left);
    assert_eq!(MIRROR.midline_part(usize::MAX), CentrePart::Other);
    let stray = SurfacePoint {
        face: FaceId(far),
        uv: [f32::NAN, 7.0],
    };
    assert_eq!(MIRROR.point(stray).face, stray.face);
    for p in [
        PathPoint::Vertex(VertexId(far)),
        PathPoint::Edge {
            edge: EdgeId(far),
            t: 0.5,
        },
    ] {
        assert_eq!(MIRROR.path_point(topo, p), p);
    }
    // Coordinates that are not a point become one: no panic, a canonical point.
    for uv in [[f32::NAN, 0.5], [f32::INFINITY, -1.0], [2.0, 2.0]] {
        let p = SurfacePoint {
            face: FaceId(11),
            uv,
        };
        assert!(MIRROR.point(p).is_canonical());
        assert_eq!(MIRROR.point(p).face, MIRROR.face(p.face));
    }
}

// ---------------------------------------------------------------------------
// 2 and 3. The sizes
// ---------------------------------------------------------------------------

/// Every vertex and its twin are mirror images to the bit, and every vertex
/// of the middle line is on the plane `x = 0`.
fn assert_mirrored(pos: &[Vec3A], what: &dyn Fn() -> String) {
    for v in (0..topo().vertex_count()).map(VertexId) {
        let (here, there) = (pos[v.index()], pos[MIRROR.vertex(v).index()]);
        // `==` on the three coordinates: 0.0 and -0.0 are one place.
        assert!(
            there == reflected(here),
            "{}, vertex {v:?}: {here:?} and {there:?}",
            what()
        );
        if MIRROR.vertex(v) == v {
            assert!(here.x == 0.0, "{}, vertex {v:?}: x = {}", what(), here.x);
        }
    }
}

#[test]
fn no_face_is_astride_the_plane_on_any_size() {
    let topo = topo();
    for (size, surfaces) in SIZES.iter() {
        for (pos, name) in surfaces.iter().zip(SURFACES) {
            for f in (0..topo.face_count()).map(FaceId) {
                let xs = topo.face_vertices(f).map(|v| pos[v.index()].x);
                let side = MIRROR.side(f);
                let sign = if side == Side::Left { 1.0 } else { -1.0 };
                let ok = xs.iter().all(|&x| sign * x >= 0.0) && xs.iter().any(|&x| sign * x > 0.0);
                assert!(ok, "size {size}, {name}, face {f:?} ({side:?}): x = {xs:?}");
            }
        }
    }
}

/// The morph targets are mirror images of themselves to the bit, and none
/// moves a vertex of the middle line sideways. (The source of
/// `HipsCirc`/`Incr` moves thirteen of them by 0.1 mm, the last decimal of
/// the file: `build_body::symmetrize_target` repairs it.)
#[test]
fn every_morph_target_is_its_own_mirror_image() {
    let n = topo().vertex_count() as usize;
    for target in &BODY.targets {
        let mut delta = vec![[0.0_f32; 3]; n];
        for (&v, d) in target.indices.iter().zip(&target.deltas) {
            delta[v as usize] = *d;
        }
        for v in (0..topo().vertex_count()).map(VertexId) {
            let twin = MIRROR.vertex(v);
            let [x, y, z] = delta[v.index()];
            if twin == v {
                assert!(x == 0.0, "{:?}, {v:?}: sideways by {x}", target.key);
            } else {
                assert_eq!(delta[twin.index()], [-x, y, z], "{:?}, {v:?}", target.key);
            }
        }
    }
}

/// The test of the plan (point 3), to the bit instead of to 1e-9 mm: on the
/// nine sizes, skin and form, a vertex and its twin are mirror images and
/// the middle line is on the plane.
#[test]
fn on_every_size_a_vertex_and_its_twin_are_mirror_images() {
    for (size, surfaces) in SIZES.iter() {
        for (pos, name) in surfaces.iter().zip(SURFACES) {
            assert_mirrored(pos, &|| format!("size {size}, {name}"));
        }
    }
}

/// The same on bodies with any weights within the limits of the fit, at
/// several amounts of the form: the skin because the targets are mirrored
/// and a twin sums the same numbers in the same order, the form because
/// `apply_form` gives the two vertices of a pair one lift.
#[test]
fn on_bodies_with_any_weights_a_vertex_and_its_twin_are_mirror_images() {
    let stencil = FormStencil::new(&BODY).expect("the body has a form");
    let mut workspace = FormWorkspace::default();
    let mut skin = vec![Vec3A::NAN; BODY.neutral.len()];
    let mut form = vec![Vec3A::NAN; skin.len()];
    // A fixed sequence (splitmix64): the same bodies on every run.
    let mut state = 0x4d6f_756c_6167_6521_u64;
    let mut unit = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        #[allow(clippy::cast_precision_loss)]
        let unit = ((z ^ (z >> 31)) >> 40) as f32 / (1_u32 << 24) as f32;
        unit
    };
    let mut evened = 0;
    for body in 0..RANDOM_BODIES {
        let mut weights = MorphWeights::zero();
        for axis in TargetAxis::ALL {
            // The axes the fit leaves alone have no limits: one unit.
            let [low, high] = match WEIGHT_LIMITS[axis.index()] {
                [low, high] if low < high => [low, high],
                _ => [-1.0, 1.0],
            };
            // One axis in three stays at zero, as on most bodies of the fit.
            let weight = low + (high - low) * unit();
            weights.set(axis, if unit() < 0.33 { 0.0 } else { weight });
        }
        apply_morph(&BODY, &weights, &mut skin);
        assert_mirrored(&skin, &|| format!("body {body} ({weights:?}), skin"));
        for amount in [1.0, 0.37] {
            evened += apply_form(&stencil, &skin, amount, &mut workspace, &mut form).evened;
            assert_mirrored(&form, &|| {
                format!("body {body} ({weights:?}), form at {amount}")
            });
        }
    }
    // The rule that makes it so is at work: the two lifts of a pair, as
    // each vertex computes its own, do differ.
    assert!(evened > 0, "no pair ever had two lifts");
}

/// The one lift for a pair is for pairs whose skin is a mirror image to
/// the bit, and for no other: on a body with one half a hair higher than
/// the other every vertex keeps the lift it computed.
#[test]
fn a_body_that_is_not_its_own_mirror_image_keeps_its_own_lifts() {
    let stencil = FormStencil::new(&BODY).expect("the body has a form");
    let mut workspace = FormWorkspace::default();
    let (_, [skin, _]) = &SIZES[SOME_SIZES[2]];
    let mut form = vec![Vec3A::NAN; skin.len()];
    let evened = apply_form(&stencil, skin, 1.0, &mut workspace, &mut form).evened;
    assert!(evened > 100, "{evened} pairs of size 54 had two lifts");

    let mut lopsided = skin.clone();
    for p in lopsided.iter_mut().filter(|p| p.x > 0.0) {
        p.y = f32::from_bits(p.y.to_bits() + 1);
    }
    let stats = apply_form(&stencil, &lopsided, 1.0, &mut workspace, &mut form);
    assert_eq!(stats.evened, 0);
    assert!(stats.lifted > 600, "the form is still there: {stats:?}");
}

// ---------------------------------------------------------------------------
// 4. The middle line
// ---------------------------------------------------------------------------

#[test]
fn the_middle_line_is_one_ring_of_the_edges_on_the_plane() {
    let topo = topo();
    let ring = MIRROR.midline();
    let on_plane = (0..topo.vertex_count())
        .filter(|&v| BODY.neutral[v as usize].x == 0.0)
        .count();
    assert_eq!(ring.len(), on_plane);
    assert_eq!(ring.len(), 188, "what M1-T10 measured on hm08");
    let mut seen = vec![false; topo.vertex_count() as usize];
    for (i, &v) in ring.iter().enumerate() {
        assert_eq!(MIRROR.vertex(v), v);
        assert!(
            !std::mem::replace(&mut seen[v.index()], true),
            "{v:?} twice"
        );
        let next = ring[(i + 1) % ring.len()];
        let h = topo.outgoing(v).find(|&h| topo.dest(h) == next);
        let h = h.unwrap_or_else(|| panic!("no edge from {v:?} to {next:?}"));
        // The two faces beside an edge of the ring are each the mirror of
        // the other.
        let twin = topo.twin(h).expect("the body is closed");
        assert_eq!(MIRROR.face(h.face()), twin.face());
    }
    // No other edge joins two vertices of the plane.
    let edges = topo.edges().filter(|&e| {
        let [a, b] = topo.edge_vertices(e);
        seen[a.index()] && seen[b.index()]
    });
    assert_eq!(edges.count(), ring.len());
}

/// The reference line `key` against the chain of vertices the map gives for
/// it, both in the order of the line: every vertex of the line is the
/// vertex of the chain at its place, and an end of the line that is inside
/// an edge is inside the last edge of the chain. Returns how many ends are.
fn ends_inside_an_edge(key: RefLineKey, chain: &[VertexId]) -> usize {
    let line = BODY.refs.line(key).expect("the body has its centres");
    assert_eq!(line.points.len(), chain.len(), "{key:?}");
    let last = chain.len() - 1;
    let mut inside = 0;
    for (i, p) in line.points.iter().enumerate() {
        match *p {
            PathPoint::Vertex(v) => assert_eq!(v, chain[i], "{key:?}, point {i}"),
            PathPoint::Edge { edge, .. } if i == 0 || i == last => {
                let [a, b] = topo().edge_vertices(edge);
                let beside = if i == 0 { chain[1] } else { chain[last - 1] };
                assert!([[a, b], [b, a]].contains(&[chain[i], beside]), "{key:?}");
                inside += 1;
            }
            other => panic!("{key:?}, point {i}: {other:?} is not on the middle line"),
        }
    }
    inside
}

#[test]
fn the_middle_line_starts_with_the_centre_front_and_goes_on_with_the_centre_back() {
    let front = MIRROR.centre_front();
    let back = MIRROR.centre_back();
    // The centre front is made of vertices of the ring. So is the centre
    // back, but for the nape, which is inside an edge of the ring: that
    // edge is the last of the centre back.
    assert_eq!(ends_inside_an_edge(RefLineKey::CenterFront, front), 0);
    let down: Vec<VertexId> = back.iter().rev().copied().collect();
    assert_eq!(ends_inside_an_edge(RefLineKey::CenterBack, &down), 1);
    let nape = BODY
        .refs
        .line(RefLineKey::CenterBack)
        .expect("a centre back");
    assert!(matches!(nape.points[0], PathPoint::Edge { .. }));

    let ring = MIRROR.midline();
    assert_eq!(&ring[..front.len()], front, "the ring starts at the throat");
    assert_eq!(&ring[front.len() - 1..][..back.len()], back);
    // The crotch ends the front and starts the back: no segment between.
    assert_eq!(front.last(), back.first());

    let parts: Vec<CentrePart> = (0..ring.len()).map(|i| MIRROR.midline_part(i)).collect();
    let count = |part| parts.iter().filter(|&&p| p == part).count();
    assert_eq!(count(CentrePart::Front), front.len() - 1);
    assert_eq!(count(CentrePart::Back), back.len() - 1);
    // Front, then back, then the rest: each one stretch.
    let changes = parts.windows(2).filter(|w| w[0] != w[1]).count();
    assert_eq!(changes, 2);
    assert_eq!(parts[0], CentrePart::Front);
    assert_eq!(parts[parts.len() - 1], CentrePart::Other);

    // Down the front, up the back, on every size.
    for (size, surfaces) in SIZES.iter() {
        let y = |v: VertexId| surfaces[0][v.index()].y;
        let z = |v: VertexId| surfaces[0][v.index()].z;
        assert!(y(front[0]) > y(front[front.len() - 1]), "size {size}");
        assert!(y(back[0]) < y(back[back.len() - 1]), "size {size}");
        assert!(
            z(front[front.len() / 2]) > z(back[back.len() / 2]),
            "size {size}"
        );
    }
}

/// A body without reference lines still has its map: the ring from the top
/// of the head towards the face, no segment named.
#[test]
fn a_body_without_references_has_a_ring_from_the_top_of_the_head() {
    let plain = MirrorMap::of_mesh(topo(), &BODY.neutral).expect("the same mesh");
    let ring = plain.midline();
    assert_eq!(ring.len(), MIRROR.midline().len());
    let pos = |v: VertexId| BODY.neutral[v.index()];
    let top = ring.iter().map(|&v| pos(v).y).fold(f32::MIN, f32::max);
    assert_eq!(pos(ring[0]).y, top);
    assert!(pos(ring[1]).z > pos(ring[ring.len() - 1]).z);
    assert!(plain.centre_front().is_empty() && plain.centre_back().is_empty());
    assert!((0..ring.len()).all(|i| plain.midline_part(i) == CentrePart::Other));
    // The same map of vertices, faces and points.
    for f in (0..topo().face_count()).map(FaceId) {
        assert_eq!(plain.face(f), MIRROR.face(f));
        assert_eq!(plain.side(f), MIRROR.side(f));
        let p = SurfacePoint::new(f, [0.3, 0.3]).expect("inside");
        assert_eq!(plain.point(p), MIRROR.point(p));
    }
}

// ---------------------------------------------------------------------------
// 5. Points
// ---------------------------------------------------------------------------

#[test]
fn every_vertex_seen_from_every_face_goes_to_its_twin() {
    let topo = topo();
    for h in (0..topo.halfedge_count()).map(HalfEdgeId) {
        let p = SurfacePoint::on_halfedge(h, 0.0);
        let image = MIRROR.point(p);
        let twin = MIRROR.vertex(topo.origin(h));
        assert_eq!(image.location(topo), Location::Vertex(twin));
        assert_eq!(MIRROR.point(image), p, "a vertex is on the lattice");
        // The middle of every edge too: a half is on the lattice.
        let middle = SurfacePoint::on_halfedge(h, 0.5);
        assert_eq!(MIRROR.point(MIRROR.point(middle)), middle);
    }
}

/// The reference lines of the left are, as places, those of the right.
#[test]
fn the_reference_lines_of_one_side_are_the_images_of_those_of_the_other() {
    let topo = topo();
    let pairs = [
        (RefLineKey::SideL, RefLineKey::SideR),
        (RefLineKey::ShoulderLineL, RefLineKey::ShoulderLineR),
        (RefLineKey::ArmholeL, RefLineKey::ArmholeR),
    ];
    let mut image = SurfacePath::new();
    for (left, right) in pairs {
        let line = |key| BODY.refs.line(key).expect("the body has its lines");
        MIRROR.path(topo, line(left), &mut image);
        image.validate(topo).expect("the image of a line is a path");
        for (size, surfaces) in SIZES.iter() {
            let (ours, theirs) = (
                image.length(topo, &surfaces[1]),
                line(right).length(topo, &surfaces[1]),
            );
            // Each line was found on its own side: the same to a micron.
            assert!(
                (ours - theirs).abs() < 1e-3,
                "size {size}, {left:?}: {ours} and {theirs}"
            );
        }
    }
    // The centres and the girths are their own images, as places.
    for key in RefLineKey::ALL {
        let line = BODY.refs.line(key).expect("the body has its lines");
        MIRROR.path(topo, line, &mut image);
        image.validate(topo).expect("the image of a line is a path");
        let pos = &SIZES[SOME_SIZES[1]].1[1];
        let (ours, theirs) = (image.length(topo, pos), line.length(topo, pos));
        assert!(
            (ours - theirs).abs() <= LENGTH_MM,
            "{key:?}: {ours} and {theirs}"
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]

    #[test]
    fn the_image_of_a_point_is_its_mirror_image(p in any_point()) {
        check_point(p)?;
    }

    #[test]
    fn a_point_of_the_middle_line_is_its_own_image(p in midline_point()) {
        prop_assert!(on_midline(p));
        prop_assert_eq!(bits(MIRROR.point(p)), bits(p));
        check_point(p)?;
    }

    /// A touch on the right and the same touch reflected by hand give the
    /// same stored point: what T15 needs to make one document of the two.
    #[test]
    fn a_point_and_its_image_settle_on_each_other(p in any_point()) {
        let image = MIRROR.point(p);
        prop_assert_eq!(bits(MIRROR.point(image)), bits(MIRROR.settled(p)));
        prop_assert_eq!(bits(MIRROR.point(MIRROR.settled(p))), bits(image));
        // Left or right, one of the two is on the left.
        if !on_midline(p) {
            prop_assert_ne!(MIRROR.side(p.face), MIRROR.side(image.face));
        }
    }
}

// ---------------------------------------------------------------------------
// 6. Paths
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn the_image_of_a_valid_path_is_a_valid_path(path in any_path(), closed in any::<bool>()) {
        let topo = topo();
        let mut path = path;
        // Closed when the walk allows it.
        path.closed = closed;
        if path.validate(topo).is_err() {
            path.closed = false;
        }
        let mut image = SurfacePath::new();
        MIRROR.path(topo, &path, &mut image);
        prop_assert_eq!(image.validate(topo), Ok(()));
        prop_assert_eq!(image.points.len(), path.points.len());
        prop_assert_eq!(image.closed, path.closed);

        // The same length, on a size and on its form.
        let (_, surfaces) = &SIZES[SOME_SIZES[path.points.len() % 3]];
        for pos in surfaces {
            let (ours, theirs) = (image.length(topo, pos), path.length(topo, pos));
            prop_assert!((ours - theirs).abs() <= LENGTH_MM, "{ours} and {theirs}");
        }

        // Point by point: the same kind, the mirror element.
        for (p, q) in path.points.iter().zip(&image.points) {
            match (*p, *q) {
                (PathPoint::Vertex(v), PathPoint::Vertex(w)) => {
                    prop_assert_eq!(w, MIRROR.vertex(v));
                }
                (PathPoint::Edge { edge, t }, PathPoint::Edge { edge: other, t: s }) => {
                    let twins = topo.edge_vertices(edge).map(|v| MIRROR.vertex(v));
                    let ends = topo.edge_vertices(other);
                    if twins == ends {
                        prop_assert_eq!(s, t);
                    } else {
                        prop_assert_eq!([ends[1], ends[0]], twins);
                        prop_assert_eq!(s, 1.0 - t);
                    }
                }
                (PathPoint::Face(a), PathPoint::Face(b)) => {
                    prop_assert_eq!(bits(b), bits(MIRROR.point(a)));
                }
                _ => prop_assert!(false, "{:?} -> {:?}", p, q),
            }
        }

        // The image of the image is the image of the image of the image of
        // the image: settled after one round.
        let (mut twice, mut thrice, mut again) = Default::default();
        MIRROR.path(topo, &image, &mut twice);
        MIRROR.path(topo, &twice, &mut thrice);
        MIRROR.path(topo, &thrice, &mut again);
        prop_assert_eq!(&thrice, &image);
        prop_assert_eq!(&again, &twice);
        prop_assert_eq!(twice.validate(topo), Ok(()));
    }
}

// ---------------------------------------------------------------------------
// 7. Errors
// ---------------------------------------------------------------------------

/// An octahedron with its vertices on the axes: its own mirror image, with
/// a ring of four vertices on the plane.
fn octahedron() -> (Topology, Vec<Vec3A>) {
    let pos = vec![
        Vec3A::X,
        Vec3A::NEG_X,
        Vec3A::Y,
        Vec3A::NEG_Y,
        Vec3A::Z,
        Vec3A::NEG_Z,
    ];
    let faces = [
        [0, 2, 4],
        [2, 1, 4],
        [1, 3, 4],
        [3, 0, 4],
        [2, 0, 5],
        [1, 2, 5],
        [3, 1, 5],
        [0, 3, 5],
    ];
    let topo = Topology::from_triangles(6, &faces).expect("an octahedron");
    (topo, pos)
}

#[test]
fn a_small_symmetric_mesh_has_its_map() {
    let (topo, pos) = octahedron();
    let map = MirrorMap::of_mesh(&topo, &pos).expect("its own mirror image");
    assert_eq!(map.vertex(VertexId(0)), VertexId(1));
    assert_eq!(
        map.midline(),
        [2, 4, 3, 5].map(VertexId),
        "from the top, forwards"
    );
    for f in (0..8).map(FaceId) {
        let x: f32 = topo.face_vertices(f).map(|v| pos[v.index()].x).iter().sum();
        assert_eq!(map.side(f) == Side::Left, x > 0.0);
        assert_eq!(map.face(map.face(f)), f);
    }
}

#[test]
fn a_mesh_that_is_not_its_own_mirror_image_has_a_typed_error() {
    let (topo, pos) = octahedron();
    let of = |pos: &[Vec3A]| MirrorMap::of_mesh(&topo, pos);

    assert_eq!(
        of(&pos[..5]),
        Err(MirrorError::Mismatch {
            positions: 5,
            vertices: 6
        })
    );

    // One vertex a bit off: it and its twin have none.
    let mut moved = pos.clone();
    moved[0].x = 1.0 + f32::EPSILON;
    assert!(matches!(
        of(&moved),
        Err(MirrorError::UnpairedVertex { vertex }) if vertex.0 <= 1
    ));
    // A vertex beside the plane, alone.
    let mut moved = pos.clone();
    moved[4].x = 1e-6;
    assert_eq!(
        of(&moved),
        Err(MirrorError::UnpairedVertex {
            vertex: VertexId(4)
        })
    );
    let mut moved = pos.clone();
    moved[3].y = f32::NAN;
    assert_eq!(
        of(&moved),
        Err(MirrorError::UnpairedVertex {
            vertex: VertexId(3)
        })
    );

    // Two vertices at the same place.
    let mut moved = pos.clone();
    moved[1] = moved[0];
    assert!(matches!(
        of(&moved),
        Err(MirrorError::CoincidentVertices { .. })
    ));

    // A square cut by the diagonal: its vertices are mirror images, its two
    // faces are astride the plane.
    let square = [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]];
    let square: Vec<Vec3A> = square.iter().map(|p| Vec3A::new(p[0], p[1], 0.0)).collect();
    let cut = Topology::from_triangles(4, &[[0, 1, 2], [0, 2, 3]]).expect("two triangles");
    assert_eq!(
        MirrorMap::of_mesh(&cut, &square),
        Err(MirrorError::StraddlingFace { face: FaceId(0) })
    );

    // Two triangles that are mirror images, wound the same way seen from
    // `+z`: one is not the other turned over.
    let pair: Vec<Vec3A> = [[1.0, 0.0], [2.0, 0.0], [1.0, 1.0]]
        .iter()
        .flat_map(|p| [Vec3A::new(p[0], p[1], 0.0), Vec3A::new(-p[0], p[1], 0.0)])
        .collect();
    let same = Topology::from_triangles(6, &[[0, 2, 4], [1, 3, 5]]).expect("two triangles");
    assert_eq!(
        MirrorMap::of_mesh(&same, &pair),
        Err(MirrorError::UnpairedFace { face: FaceId(0) })
    );
    // Turned over, they are a mesh with a map but without a middle line.
    let turned = Topology::from_triangles(6, &[[0, 2, 4], [1, 5, 3]]).expect("two triangles");
    assert_eq!(
        MirrorMap::of_mesh(&turned, &pair),
        Err(MirrorError::NoMidline)
    );

    // Two triangles that share the edge on the plane: the line ends.
    let wings = vec![Vec3A::Y, Vec3A::NEG_Y, Vec3A::X, Vec3A::NEG_X];
    let open = Topology::from_triangles(4, &[[0, 1, 2], [1, 0, 3]]).expect("two triangles");
    assert!(matches!(
        MirrorMap::of_mesh(&open, &wings),
        Err(MirrorError::MidlineBranch { .. })
    ));
}

/// A body whose centre front is not on the middle line is refused.
#[test]
fn a_centre_that_leaves_the_middle_line_is_an_error() {
    let mut body = BODY.clone();
    let slot = body
        .refs
        .lines
        .iter_mut()
        .find(|line| line.0 == RefLineKey::CenterFront)
        .expect("the body has its centre front");
    // The side line in the place of the centre front.
    slot.1 = BODY.refs.line(RefLineKey::SideL).expect("a side").clone();
    assert_eq!(
        MirrorMap::new(&body),
        Err(MirrorError::CentreOffMidline {
            line: RefLineKey::CenterFront
        })
    );

    let mut body = BODY.clone();
    let slot = body
        .refs
        .lines
        .iter_mut()
        .find(|line| line.0 == RefLineKey::CenterBack)
        .expect("the body has its centre back");
    slot.1.points.reverse();
    assert_eq!(
        MirrorMap::new(&body),
        Err(MirrorError::CentreOffMidline {
            line: RefLineKey::CenterBack
        })
    );
}

// ---------------------------------------------------------------------------
// What the report of the task quotes
// ---------------------------------------------------------------------------

/// `cargo test --release -p mou-mesh --test body_mirror -- --ignored --nocapture`
#[test]
#[ignore = "prints measurements; run it in release"]
fn report() {
    use std::hint::black_box;
    use std::time::Instant;

    let topo = topo();
    let build = |runs: u32| {
        let start = Instant::now();
        for _ in 0..runs {
            black_box(MirrorMap::new(black_box(&BODY)).expect("a map"));
        }
        start.elapsed().as_secs_f64() * 1e3 / f64::from(runs)
    };
    build(20);
    println!("MirrorMap::new: {:.3} ms", build(200));

    let points: Vec<SurfacePoint> = (0..topo.face_count())
        .map(|f| SurfacePoint::new(FaceId(f), [0.2, 0.3]).expect("inside"))
        .collect();
    let start = Instant::now();
    let mut sum = 0.0;
    for _ in 0..100 {
        for &p in &points {
            sum += MIRROR.point(black_box(p)).uv[0];
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let each = start.elapsed().as_secs_f64() * 1e9 / (100.0 * points.len() as f64);
    println!("MirrorMap::point: {each:.2} ns ({sum})");

    let ring = MIRROR.midline();
    let count = |part| {
        (0..ring.len())
            .filter(|&i| MIRROR.midline_part(i) == part)
            .count()
    };
    println!(
        "middle line: {} vertices; segments: front {}, back {}, other {}",
        ring.len(),
        count(CentrePart::Front),
        count(CentrePart::Back),
        count(CentrePart::Other)
    );
    for (size, surfaces) in SIZES.iter() {
        for (pos, name) in surfaces.iter().zip(SURFACES) {
            let mut line = SurfacePath::new();
            line.closed = true;
            line.points
                .extend(ring.iter().map(|&v| PathPoint::Vertex(v)));
            let part = |vertices: &[VertexId]| {
                let points = vertices.iter().map(|&v| PathPoint::Vertex(v)).collect();
                let closed = false;
                SurfacePath { points, closed }.length(topo, pos)
            };
            let differ = (0..topo.vertex_count())
                .filter(|&v| {
                    let twin = MIRROR.vertex(VertexId(v)).index();
                    pos[twin] != reflected(pos[v as usize])
                })
                .count();
            println!(
                "size {size} {name}: ring {:.1} mm, front {:.1}, back {:.1}; \
                 vertices not mirrored to the bit: {differ}",
                line.length(topo, pos),
                part(MIRROR.centre_front()),
                part(MIRROR.centre_back()),
            );
        }
    }

    // Which corners the reflection exchanges, over the faces.
    let mut kept = [0_u32; 3];
    for f in (0..topo.face_count()).map(FaceId) {
        let twins = topo.face_vertices(f).map(|v| MIRROR.vertex(v));
        let image = topo.face_vertices(MIRROR.face(f));
        let corner = (0..3)
            .find(|&c| image[c] == twins[c])
            .expect("one corner stays");
        kept[corner] += 1;
    }
    println!("faces by the corner the reflection keeps: {kept:?}");
}
