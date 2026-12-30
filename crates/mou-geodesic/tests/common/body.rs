//! The real body at the sizes of the table, as the skin and as the tailoring
//! form, and lines drawn at random over it: what `curve_folds.rs` and
//! `curve_form.rs` share.
//!
//! The bodies are built like the document builds them: the asset, fitted to
//! the measurements of the size and morphed, then the form of that skin
//! (`mou-mesh` with the feature `body`, for these tests only).

// Each of the two tests uses a part of this.
#![allow(dead_code)]

use glam::{DVec3, Vec3A};
use mou_geodesic::BodySurface;
use mou_math::Ray;
use mou_mesh::body::zones::FaceZone;
use mou_mesh::body::{
    BodyAsset, Fitter, FormStencil, FormWorkspace, MeasureKey, MorphWeights, SizeRow, apply_form,
    apply_morph,
};
use mou_mesh::{Bvh, FaceId, PathPoint, SurfacePoint, Topology, vertex_normals};

const ASSET: &[u8] = include_bytes!("../../../../assets/body/female-v1.moubody");

/// A surface of the body at one size of the table: the skin or the form.
pub struct Body {
    pub topo: Topology,
    pub pos: Vec<Vec3A>,
    pub normals: Vec<Vec3A>,
    pub bvh: Bvh,
}

impl Body {
    /// The skin at `size`.
    pub fn of_size(asset: &BodyAsset, size: u32) -> Self {
        let row = SizeRow::of(size).expect("a size of the table");
        Self::of_measurements(asset, &row.measurements())
    }

    /// The skin fitted to `measurements` (`MeasureKey` order, mm).
    pub fn of_measurements(asset: &BodyAsset, measurements: &[f64; MeasureKey::COUNT]) -> Self {
        let mut weights = MorphWeights::zero();
        Fitter::new(asset).fit(measurements, &mut weights);
        let mut pos = vec![Vec3A::NAN; asset.neutral.len()];
        apply_morph(asset, &weights, &mut pos);
        Self::with_positions(asset.topology.clone(), pos)
    }

    /// The full tailoring form of this skin: the working surface of the
    /// document (`BodyScene` with `form = 1`), with its own normals and BVH.
    pub fn form(&self, stencil: &FormStencil) -> Self {
        let mut pos = self.pos.clone();
        apply_form(
            stencil,
            &self.pos,
            1.0,
            &mut FormWorkspace::default(),
            &mut pos,
        );
        Self::with_positions(self.topo.clone(), pos)
    }

    fn with_positions(topo: Topology, pos: Vec<Vec3A>) -> Self {
        let mut normals = vec![Vec3A::ZERO; pos.len()];
        vertex_normals(&topo, &pos, &mut normals);
        let bvh = Bvh::build(&topo, &pos);
        Self {
            topo,
            pos,
            normals,
            bvh,
        }
    }

    pub fn surface(&self) -> BodySurface<'_> {
        BodySurface {
            topo: &self.topo,
            pos: &self.pos,
            normals: &self.normals,
            bvh: &self.bvh,
        }
    }

    /// Unit normal of the surface at `point`, interpolated from the
    /// vertices: the one a spline reads at its nodes.
    pub fn normal(&self, point: SurfacePoint) -> Vec3A {
        let [a, b, c] = self
            .topo
            .face_vertices(point.face)
            .map(|v| self.normals[v.index()]);
        let [wa, wb, wc] = point.barycentric();
        (a * wa + b * wb + c * wc).normalize_or_zero()
    }

    pub fn at(&self, point: SurfacePoint) -> DVec3 {
        PathPoint::from_surface_point(&self.topo, point).position_f64(&self.topo, &self.pos)
    }
}

pub fn asset() -> BodyAsset {
    BodyAsset::decode(ASSET).expect("the body asset of the repository")
}

/// For every face, whether it is trunk as the form means it
/// (`FormStencil::new`): a face without a zone whose three vertices are, on
/// the neutral body, between the bottom of the form (40 mm above the crotch)
/// and its top (the height of the shoulder points). Arms, legs, neck and
/// head are out.
pub fn trunk_faces(asset: &BodyAsset, stencil: &FormStencil) -> Vec<bool> {
    let span = stencil.span();
    (0..asset.topology.face_count())
        .map(|face| {
            asset.zones[face as usize] == FaceZone::NONE
                && asset.topology.face_vertices(FaceId(face)).iter().all(|v| {
                    let y = f64::from(asset.neutral[v.index()].y);
                    y >= span.bottom_mm && y <= span.top_mm
                })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Lines at random over the torso
// ---------------------------------------------------------------------------

/// `SplitMix64` (Steele, Lea, Flood 2014).
pub struct Rng(pub u64);

impl Rng {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform over the multiples of 2^-24 in `[0, 1)`.
    #[allow(clippy::cast_precision_loss)]
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1_u32 << 24) as f32
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

/// Heights between which the lines start, mm: from the hips to the
/// shoulders of every size.
const TORSO_Y_MM: [f32; 2] = [820.0, 1380.0];

/// Distance between consecutive nodes, mm, as in the review.
const NODE_GAP_MM: [f32; 2] = [40.0, 120.0];

/// Nodes of a line drawn at random over the torso: a start seen from
/// somewhere around the body, then three to six nodes in all, each 40 to
/// 120 mm from the one before in a direction that turns by at most 70° at a
/// time, brought back on the body. `None` if the walk left the body.
pub fn random_nodes(body: &Body, rng: &mut Rng) -> Option<Vec<SurfacePoint>> {
    let (topo, pos) = (&body.topo, &body.pos);
    let angle = rng.range(0.0, std::f32::consts::TAU);
    let y = rng.range(TORSO_Y_MM[0], TORSO_Y_MM[1]);
    let inwards = Vec3A::new(-angle.sin(), 0.0, -angle.cos());
    let ray = Ray::new(Vec3A::new(0.0, y, 0.0) - inwards * 700.0, inwards);
    let hit = body.bvh.raycast(topo, pos, &ray, 700.0)?;
    let mut nodes = vec![hit.point];
    let mut at = hit.point.position(topo, pos);
    let mut heading = Vec3A::new(
        rng.range(-1.0, 1.0),
        rng.range(-1.0, 1.0),
        rng.range(-1.0, 1.0),
    )
    .try_normalize()?;
    let count = 3 + rng.next_u64() % 4;
    for _ in 1..count {
        let wobble = Vec3A::new(
            rng.range(-1.0, 1.0),
            rng.range(-1.0, 1.0),
            rng.range(-1.0, 1.0),
        );
        heading = (heading + wobble * 0.7).try_normalize()?;
        let gap = rng.range(NODE_GAP_MM[0], NODE_GAP_MM[1]);
        let hit = body
            .bvh
            .closest_point(topo, pos, at + heading * gap, 2.0 * gap, |_| true)?;
        let next = hit.point.position(topo, pos);
        // Along the surface, not into it: the next node is where the body is
        // closest to the point aimed at, and the heading follows.
        heading = (next - at).try_normalize()?;
        at = next;
        nodes.push(hit.point);
    }
    Some(nodes)
}
