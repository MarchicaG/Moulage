//! The body at the size of the document (D27): measurements → weights → skin positions →
//! normals → refitted BVH → tailoring form → its normals and refitted BVH → ease → its
//! normals and refitted BVH → reference polylines → measured values.
//!
//! Everything here is derived: [`BodyScene::update`] remembers the measurements, the form
//! and the ease it last computed and recomputes only what follows from those that differ
//! (exact comparison, D27). The fitting starts from zero weights every time (D18), so the
//! body is a pure function of the eight measurements, the form and the ease: two histories
//! that reach the same document give the same positions, bit for bit.
//!
//! # The nodes and their keys
//!
//! | Node | Key | Recomputed |
//! | --- | --- | --- |
//! | skin (fit, morph, normals, BVH) | the measurements | when they change |
//! | form | the measurements and the form | when either changes; `form_revision` grows |
//! | ease field | `form_revision` | with the form, but not while a gesture moves it (M3-d R2, below) |
//! | ease, and the legs of the garment on it | `form_revision` and the ease | when either changes: a drag of the ease redoes this node only |
//!
//! # The ease field during a gesture (M3-d R2)
//!
//! The field of the ease ([`EaseField`]) costs some 3 ms to rebuild, more than a frame of
//! the body may take (`scene/body_update`, 2 ms). [`BodyScene::update_in_gesture`] keeps the
//! field of the shape before: during a drag of a measurement, a size or the form, with ease,
//! the new shape is eased with the field of an older one (safe: no ease at 0, no lift above
//! the ease, symmetric; but a fold the old field had mended may show in a cleft until it is
//! rebuilt). [`BodyScene::update`] rebuilds a field left behind: the engine calls it once
//! the gesture is over, or at its first frame in which the body does not move. Without ease
//! no field is ever built or rebuilt. The first field of a body (and the tree of its
//! workspace, some 4 ms and the only allocations of the node) is built at the first ease
//! above 0, in a gesture or not: there is no older field to use. The body of the service
//! engine of the sizes takes a copy of the workspace of the body of the UI
//! ([`BodyScene::share_ease_workspace`], D122) and refits its tree.
//!
//! [`BodyScene::revision`] grows whenever any of them changes: everything on the body (curves,
//! cut, pieces, pattern) keys on it, so a new ease is a new body for them, as a new size is.
//!
//! # Two shapes of one topology (D44 of `docs/plans/M2-forma.md`)
//!
//! - The **skin** is the body itself: the fit and the measured values come from it
//!   ([`BodyScene::skin_positions`]); the measurements and the sizes do not depend on the form.
//! - The **working surface** is what lines are drawn on, pieces are cut and flattened from,
//!   and the body is drawn as (`docs/DECISIONS.md`, "M2-F04"): the ease
//!   ([`Document::fit`](crate::Document::fit)) applied to the tailoring form
//!   ([`mou_mesh::body::form`]) with the document's `form` above zero, or to the skin at
//!   zero. Without ease it is the form, or the skin, itself (no copy, no computation). [`BodyScene::surface`],
//!   [`BodyScene::positions`], [`BodyScene::normals`], [`BodyScene::bvh`],
//!   [`BodyScene::raycast`], the landmarks and the reference and measurement polylines are
//!   those of the working surface: every consumer of the body works on it without knowing.
//!
//! Anchors (a face and barycentric coordinates) name the same point of the cloth on every
//! shape: the form and the ease move vertices, never the topology.
//!
//! # A body for each garment (`docs/plans/M8-agio-vita.md`, via B)
//!
//! A skirt and a top apart in one document ([`crate::scene::hang`], "Garments apart") are held
//! each at its own place, so the ease is not one function of the body any more. Each garment
//! has its surface with the ease: the same form and the same field, its own hold.
//!
//! - Garment 0 is the lowest, and its surface is the working surface itself: below the strip
//!   that parts it from the next it is the surface of that garment alone, to the bit, on every
//!   vertex of a face that is under its top line or that the line may cross
//!   ([`LINE_RISE_MM`]), and of the faces round those, so that the normals there are those of
//!   that surface too; above, it goes over to the surface of the garment above in
//!   [`APART_RAMP_MM`]. This is the surface that is drawn round the body and that the pointer
//!   hits, and where whatever is of no garment lies (a line through both, the cut, the centres,
//!   the landmarks).
//! - Garment `g > 0` has a surface of its own, whole ([`BodyScene::positions_of`],
//!   [`BodyScene::surface_of`]): the last is that of the garment on top, the one a document of
//!   that garment alone has. The lines whose nodes are all of the garment run on it
//!   ([`BodyScene::garment_of`]), and its pieces are flattened and placed from it.
//!
//! Which garment a point is of is read from its height on the neutral body
//! ([`BodyScene::garment_at`]), as the garments are told apart: the same on every size and at
//! every ease. With one garment there is the working surface alone, as before: nothing is
//! computed or kept for the others. Each garment more is one more ease, its normals and its
//! refitted tree at every step of the ease (0.15 ms by the parts, `body/ease`, `body/normals`
//! and `real/bvh_refit_44` of the baseline; `scene/body_update_apart` measures the frame), and
//! about 1 MB of memory on the CPU for the body of 13 380 vertices (positions, normals and
//! tree), kept until the scene goes. Nothing on the GPU, where the working surface alone is
//! drawn, as before.
//!
//! The topology never changes: the BVHs are built once at load (the one of the ease field at
//! the first ease) and refitted afterwards. At steady state an update allocates nothing
//! (`tests/no_alloc.rs`).
//!
//! The measurements and the sizes come from the skin: neither the form nor the ease changes
//! them, to the bit.

use glam::Vec3A;
use mou_geodesic::BodySurface;
use mou_math::{Aabb, Ray};
use mou_mesh::body::zones::FaceZone;
use mou_mesh::body::{
    BodyAsset, EaseField, EaseFieldStats, EaseStats, EaseWorkspace, FitResult, Fitter, FormStats,
    FormStencil, FormWorkspace, HoldAt, LegStencil, LegWorkspace, MeasureDef, MorphWeights, Placer,
    REACHED_TOLERANCE_MM, RefPoints, WaistHold, apply_ease_held, apply_form, apply_legs,
    apply_morph, leg_amount,
};
use mou_mesh::{Bvh, FaceId, RayHit, SurfacePath, SurfacePoint, Topology};

use crate::doc::{EASE_MAX_MM, Measurement, Measurements};
use crate::lines::{Anchor, Lines, NodeId};
use crate::refs::{LandmarkKey, RefLineKey};
use crate::scene::hang::Under;
use crate::scene::limbs::LimbRings;

/// A polyline on the body, for drawing: points in order, `closed` if the last joins the first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Polyline<'a> {
    pub points: &'a [Vec3A],
    pub closed: bool,
}

/// The surface with the ease of a garment above the lowest (module docs, "A body for each
/// garment").
struct Shape {
    positions: Vec<Vec3A>,
    normals: Vec<Vec3A>,
    bvh: Bvh,
}

/// How far over its highest node a line all round may rise between two nodes, mm: a face with
/// a vertex lower than this over the top line of a garment may be one the line crosses, and
/// is of that garment whole.
pub const LINE_RISE_MM: f32 = 10.0;

/// The height in which the working surface goes over from the surface of a garment to that of
/// the garment above, mm, from [`LINE_RISE_MM`] over the top line of the first: the body that
/// is drawn has no step there. 40 mm for the 19 mm at most between an ease held and one that
/// is not.
pub const APART_RAMP_MM: f32 = 40.0;

/// The body at the size of the document. See the [module docs](self).
pub struct BodyScene {
    asset: BodyAsset,
    fitter: Fitter,
    weights: MorphWeights,
    /// The skin: positions, normals and BVH of the fitted body.
    positions: Vec<Vec3A>,
    normals: Vec<Vec3A>,
    bvh: Bvh,
    /// The tailoring form of the skin: up to date while `on_form`, stale otherwise.
    form_positions: Vec<Vec3A>,
    form_normals: Vec<Vec3A>,
    form_bvh: Bvh,
    /// `None` if the asset has no trunk to build a form on: the working surface is the skin.
    stencil: Option<FormStencil>,
    form_ws: FormWorkspace,
    form_stats: FormStats,
    /// The amount of form of the current shape, in `[0, 1]`, `+0.0` for none.
    form: f32,
    /// Whether the surface under the ease is the form (`form > 0` and a stencil), not the
    /// skin.
    on_form: bool,
    /// Grows (wrapping) every time the surface under the ease changes: the key of the ease
    /// field.
    form_revision: u32,
    /// The surface with the ease: up to date while `on_ease`, stale otherwise.
    ease_positions: Vec<Vec3A>,
    ease_normals: Vec<Vec3A>,
    ease_bvh: Bvh,
    /// The field of the ease (`mou_mesh::body::ease`) and its workspace, with the tree of
    /// the surface under the ease: empty until the first ease above 0.
    ease_field: EaseField,
    ease_ws: EaseWorkspace,
    /// The `form_revision` the ease field was built for; `None` before the first.
    ease_field_for: Option<u32>,
    /// What the last rebuild of the ease field found.
    ease_field_stats: EaseFieldStats,
    ease_stats: EaseStats,
    /// The legs of the garment (`mou_mesh::body::legs`); `None` if the body has none.
    legs: Option<LegStencil>,
    legs_ws: LegWorkspace,
    /// The ease of the current shape, mm, in `[0, EASE_MAX_MM]`, `+0.0` for none.
    ease_mm: f32,
    /// The ease of the current shape is held at the waist or at the bust, down to here
    /// ([`crate::scene::hang::Hang::hold_at`]); `None` if it is not, and without ease.
    hold_at: Option<HoldAt>,
    /// The garments under the one of `hold_at` and apart from it, from the lowest
    /// ([`crate::scene::hang::Hang::under`]); none without ease.
    under: Vec<Under>,
    /// The garment of every node of the document, by increasing id, as it was before the gesture
    /// that is open ([`BodyScene::keep_garments`]). Empty with one garment.
    kept: Vec<(NodeId, u32)>,
    /// The surfaces of the garments above the lowest, one for each of `under`: up to date while
    /// `on_ease`. More may be left from a document of more garments.
    apart: Vec<Shape>,
    /// Per vertex, the garment whose surface the working surface is there, from 0, the lowest;
    /// between two whole numbers, between the two surfaces. Empty until `under` asks for it.
    level: Vec<f32>,
    /// The scratch of `level`.
    bound: Vec<f32>,
    /// Whether the working surface is the one with the ease (`ease_mm > 0`).
    on_ease: bool,
    /// What the ease adds to the girths at the bust, the waist and the hips, mm.
    ease_gain_mm: [f32; 3],
    /// The landmarks and the reference lines on the working surface.
    refs: RefPoints,
    /// The rings of the arms and of the legs, on it too.
    limbs: LimbRings,
    /// What each measurement measures, as a polyline to light up (`HighlightMeasurement`),
    /// back to back in [`Measurement`] order.
    measure_points: Vec<Vec3A>,
    measure_ends: [u32; Measurement::COUNT],
    measure_closed: [bool; Measurement::COUNT],
    /// The fit of `inputs`; for the neutral body (no inputs yet) its own measurements.
    fit: FitResult,
    /// The measurements of the current shape; `None` for the neutral shape of the asset.
    inputs: Option<[f64; Measurement::COUNT]>,
    bounds: Aabb,
    revision: u32,
    /// Grows (wrapping) every time the skin changes, never with the form or the ease: the key
    /// of the distance field of the skin (M4-T17).
    skin_revision: u32,
}

impl BodyScene {
    /// The neutral body of `asset`: its BVH is built here, once. Allocates; the first
    /// [`BodyScene::update`] gives the body its size.
    pub fn new(asset: BodyAsset) -> Self {
        let bvh = Self::neutral_bvh(&asset);
        Self::with_neutral_bvh(asset, bvh)
    }

    /// The BVH of the neutral shape of `asset`: the first half of [`BodyScene::new`], for
    /// whoever makes a scene in two steps (the service engine of the check of the sizes,
    /// M5-T08, a step per slice).
    pub fn neutral_bvh(asset: &BodyAsset) -> Bvh {
        let _span = tracing::debug_span!("bvh_build").entered();
        Bvh::build(&asset.topology, &asset.neutral)
    }

    /// The BVH of the neutral shape of the body of this scene, as
    /// [`BodyScene::neutral_bvh`] builds it, to the bit, without building it: the tree of the
    /// skin was built on the neutral shape and only refitted since, so a copy refitted to the
    /// neutral shape is that tree again. For the service engines: a tenth of a build.
    pub(crate) fn neutral_tree(&self) -> Bvh {
        let _span = tracing::debug_span!("bvh_neutral").entered();
        let mut bvh = self.bvh.clone();
        bvh.refit(&self.asset.topology, &self.asset.neutral);
        bvh
    }

    /// [`BodyScene::new`] with `bvh`, the [`BodyScene::neutral_bvh`] of `asset`.
    pub fn with_neutral_bvh(asset: BodyAsset, bvh: Bvh) -> Self {
        let _span = tracing::debug_span!("body_scene_new").entered();
        let mut fitter = Fitter::new(&asset);
        let weights = MorphWeights::zero();
        let achieved_mm = fitter.measure(&weights);
        let positions = asset.neutral.clone();
        let mut normals = vec![Vec3A::ZERO; positions.len()];
        mou_mesh::vertex_normals(&asset.topology, &positions, &mut normals);
        let stencil = match FormStencil::new(&asset) {
            Ok(stencil) => Some(stencil),
            Err(error) => {
                tracing::error!(%error, "no tailoring form for this body: lines stay on the skin");
                None
            }
        };
        let mut form_positions = positions.clone();
        let mut form_ws = FormWorkspace::default();
        if let Some(stencil) = &stencil {
            // Sizes the workspace once, here: the first form of a frame allocates nothing.
            apply_form(stencil, &positions, 1.0, &mut form_ws, &mut form_positions);
        }
        let mut scene = Self {
            fitter,
            weights,
            bounds: Aabb::from_points(&positions),
            ease_positions: positions.clone(),
            ease_normals: normals.clone(),
            ease_bvh: bvh.clone(),
            ease_field: EaseField::new(),
            ease_ws: EaseWorkspace::default(),
            ease_field_for: None,
            ease_field_stats: EaseFieldStats::default(),
            ease_stats: EaseStats::default(),
            legs: LegStencil::new(&asset),
            legs_ws: LegWorkspace::default(),
            ease_mm: 0.0,
            hold_at: None,
            under: Vec::new(),
            kept: Vec::new(),
            apart: Vec::new(),
            level: Vec::new(),
            bound: Vec::new(),
            on_ease: false,
            ease_gain_mm: [0.0; 3],
            form_revision: 0,
            form_positions,
            form_normals: normals.clone(),
            form_bvh: bvh.clone(),
            stencil,
            form_ws,
            form_stats: FormStats::default(),
            form: 0.0,
            on_form: false,
            positions,
            normals,
            bvh,
            refs: RefPoints::new(),
            limbs: LimbRings::find(&asset),
            measure_points: Vec::new(),
            measure_ends: [0; Measurement::COUNT],
            measure_closed: [false; Measurement::COUNT],
            fit: FitResult {
                achieved_mm,
                residual_mm: [0.0; Measurement::COUNT],
                converged: true,
            },
            inputs: None,
            revision: 0,
            skin_revision: 0,
            asset,
        };
        // Sizes the polyline buffers: later updates rewrite them in place.
        scene.refresh_references();
        scene
    }

    /// Gives the body the `measurements`, the tailoring `form` (`avatar.form`, D42: 0 is the
    /// skin, 1 the full form; outside `[0, 1]` it is clamped, NaN is 0) and the `ease_mm` of
    /// the garment (`fit.easeMm`: outside `[0, EASE_MAX_MM]` it is clamped, NaN is 0).
    /// Returns `true` if the shape changed, `false` if these are the inputs of the current
    /// shape (compared bit for bit) and its ease field is that of its form. A change of `form`
    /// alone keeps the fit and the skin; a change of `ease_mm` alone keeps the form too, and
    /// redoes only the ease.
    ///
    /// The ease field follows the surface under the ease: rebuilt here if that changed, or if
    /// [`BodyScene::update_in_gesture`] left it behind (see the [module docs](self)).
    ///
    /// With a `hold_at` the ease is held at the waist or at the bust, for a garment that hangs from it
    /// ([`crate::scene::hang::Hang::hold_at`]): an input as the ease is, nothing without ease.
    pub fn update(
        &mut self,
        measurements: &Measurements,
        form: f32,
        ease_mm: f32,
        hold_at: Option<HoldAt>,
    ) -> bool {
        self.update_with(measurements, form, ease_mm, hold_at, &[], false)
    }

    /// [`BodyScene::update`], or [`BodyScene::update_in_gesture`] with `in_gesture`, for a
    /// document of more garments apart: `under` are those under the garment of `hold_at`, from
    /// the lowest ([`crate::scene::hang::Hang::under`]), each with a surface of its own (module
    /// docs, "A body for each garment"). An input as the ease is, nothing without ease. The
    /// first time, and with more garments than ever before, it allocates their surfaces.
    pub fn update_apart(
        &mut self,
        measurements: &Measurements,
        form: f32,
        ease_mm: f32,
        hold_at: Option<HoldAt>,
        under: &[Under],
        in_gesture: bool,
    ) -> bool {
        self.update_with(measurements, form, ease_mm, hold_at, under, in_gesture)
    }

    /// [`BodyScene::update`] for a frame of a gesture that moves the body (a drag of a
    /// measurement, a size, the form, the ease): a new surface under the ease is eased with the
    /// field of the one before, which is rebuilt by the first [`BodyScene::update`] (M3-d R2).
    /// The first field of the body is built here all the same.
    pub fn update_in_gesture(
        &mut self,
        measurements: &Measurements,
        form: f32,
        ease_mm: f32,
        hold_at: Option<HoldAt>,
    ) -> bool {
        self.update_with(measurements, form, ease_mm, hold_at, &[], true)
    }

    /// Where the ease of every garment is held: of those under another, from the lowest, then
    /// of the one on top.
    fn holds(&self) -> impl Iterator<Item = Option<HoldAt>> + '_ {
        let under = self.under.iter().map(|under| under.hold);
        under.chain(std::iter::once(self.hold_at))
    }

    /// Whether the ease is less at the waist than elsewhere, because a garment hangs from it:
    /// `false` for an ease too small to be held.
    pub fn waist_held(&self) -> bool {
        self.holds().any(|at| matches!(at, Some(HoldAt::Waist(_))))
            && self.ease_mm * std::f32::consts::TAU > WAIST_EASE_GIRTH_MM
    }

    /// Whether the ease is less at the bust than elsewhere, because a garment hangs from it.
    pub fn bust_held(&self) -> bool {
        self.holds().any(|at| matches!(at, Some(HoldAt::Bust(_))))
            && self.ease_mm * std::f32::consts::TAU > BUST_EASE_GIRTH_MM
    }

    /// How many garments have a surface with the ease: 1, but for garments apart with ease
    /// (module docs, "A body for each garment").
    pub fn garments(&self) -> u32 {
        let under = if self.on_ease { self.under.len() } else { 0 };
        u32::try_from(under).unwrap_or(0) + 1
    }

    /// The garment a point of the body is of, from 0, the lowest: how many of the strips that
    /// part two garments are under it on the neutral body. A point on an arm, a hand or the
    /// head is of the garment on top. 0 with one garment, and for a point that is not on the
    /// body. Allocates nothing.
    pub fn garment_at(&self, at: Anchor) -> u32 {
        if self.garments() == 1 {
            return 0;
        }
        self.surface_point(at)
            .map_or(0, |point| self.garment_of_point(point))
    }

    /// [`BodyScene::garment_at`] for a point of the body.
    pub fn garment_of_point(&self, point: SurfacePoint) -> u32 {
        if self.garments() == 1 {
            return 0;
        }
        let zone = self.asset.zones.get(point.face.index()).copied();
        let garment = if zone.unwrap_or(FaceZone::NONE).intersects(AWAY) {
            self.under.len()
        } else {
            let height = point.position(&self.asset.topology, &self.asset.neutral).y;
            let under = |strip: &&Under| height >= strip.above;
            self.under.iter().filter(under).count()
        };
        u32::try_from(garment).unwrap_or(0)
    }

    /// Takes note of the garment of every node of `lines`; with `in_gesture` those noted before
    /// stay. The strips that part the garments are still in a gesture
    /// ([`crate::scene::hang::Hang::update`]) and the nodes are not: the hem of a top dragged past
    /// the strip would jump to the body of the skirt, some 10 mm away, and back. `true` if a
    /// node is of another garment than before. Allocates only for more nodes than ever before.
    pub fn keep_garments(&mut self, lines: &Lines, in_gesture: bool) -> bool {
        if in_gesture {
            return false;
        }
        if self.garments() == 1 {
            let had = self.kept.iter().any(|&(_, garment)| garment != 0);
            self.kept.clear();
            return had;
        }
        let mut kept = std::mem::take(&mut self.kept);
        let nodes = || lines.node_ids().iter().zip(lines.node_anchors());
        let now = || nodes().map(|(&id, &at)| (id, self.garment_at(at)));
        let same = kept.iter().copied().eq(now());
        if !same {
            kept.clear();
            kept.extend(now());
        }
        self.kept = kept;
        !same
    }

    /// The garment of the node `id` at `at`: the one kept ([`BodyScene::keep_garments`]), or
    /// [`BodyScene::garment_at`] for a node of the gesture that is open.
    pub fn garment_of_node(&self, id: NodeId, at: Anchor) -> u32 {
        if self.garments() == 1 {
            return 0;
        }
        match self.kept.binary_search_by_key(&id, |&(id, _)| id) {
            Ok(i) => self.kept[i].1,
            Err(_) => self.garment_at(at),
        }
    }

    /// The garment whose surface a line through `nodes`, at `anchors`, runs on: the one all of
    /// them are of, or 0, the working surface, for a line through more garments and for no node
    /// at all.
    pub fn garment_of(&self, nodes: &[NodeId], anchors: &[Anchor]) -> u32 {
        if self.garments() == 1 {
            return 0;
        }
        let mut garments =
            (nodes.iter().zip(anchors)).map(|(&id, &at)| self.garment_of_node(id, at));
        let first = garments.next().unwrap_or(0);
        if garments.all(|garment| garment == first) {
            first
        } else {
            0
        }
    }

    /// The surface of `garment` ([`BodyScene::garment_at`]): the working surface for the
    /// lowest, and with one garment.
    fn shape_of(&self, garment: u32) -> Option<&Shape> {
        let above = (garment as usize).checked_sub(1)?;
        if above < self.under.len() && self.on_ease {
            self.apart.get(above)
        } else {
            None
        }
    }

    /// The positions of the surface of `garment`: [`BodyScene::positions`] for garment 0.
    pub fn positions_of(&self, garment: u32) -> &[Vec3A] {
        self.shape_of(garment)
            .map_or_else(|| self.positions(), |shape| &shape.positions)
    }

    /// The normals of the surface of `garment`: [`BodyScene::normals`] for garment 0.
    pub fn normals_of(&self, garment: u32) -> &[Vec3A] {
        self.shape_of(garment)
            .map_or_else(|| self.normals(), |shape| &shape.normals)
    }

    /// The surface of `garment`, which its lines lie on: [`BodyScene::surface`] for garment 0.
    pub fn surface_of(&self, garment: u32) -> BodySurface<'_> {
        match self.shape_of(garment) {
            Some(shape) => BodySurface {
                topo: &self.asset.topology,
                pos: &shape.positions,
                normals: &shape.normals,
                bvh: &shape.bvh,
            },
            None => self.surface(),
        }
    }

    /// Whether the working surface is eased with the field of an older surface under the ease
    /// ([`BodyScene::update_in_gesture`]); `false` without ease.
    pub fn ease_field_behind(&self) -> bool {
        self.on_ease && self.ease_field_for != Some(self.form_revision)
    }

    fn update_with(
        &mut self,
        measurements: &Measurements,
        form: f32,
        ease_mm: f32,
        hold_at: Option<HoldAt>,
        under: &[Under],
        in_gesture: bool,
    ) -> bool {
        let target = measurements.values();
        // `+0.0` for none: `-0.0`, a negative amount and NaN are the skin, with one bit pattern.
        let form = if form > 0.0 { form.min(1.0) } else { 0.0 };
        let ease_mm = if ease_mm > 0.0 {
            ease_mm.min(EASE_MAX_MM)
        } else {
            0.0
        };
        // Without ease there is nothing to hold.
        let hold_at = hold_at.filter(|_| ease_mm > 0.0);
        let under = if ease_mm > 0.0 { under } else { &[] };
        let same_body = self
            .inputs
            .is_some_and(|inputs| inputs.map(f64::to_bits) == target.map(f64::to_bits));
        let same_form = same_body && form.to_bits() == self.form.to_bits();
        if same_form
            && ease_mm.to_bits() == self.ease_mm.to_bits()
            && hold_at == self.hold_at
            && under == self.under
            && (in_gesture || !self.ease_field_behind())
        {
            return false;
        }
        let _span = tracing::debug_span!("body_update").entered();
        if !same_body {
            self.fit = self.fitter.fit(&target, &mut self.weights);
            apply_morph(&self.asset, &self.weights, &mut self.positions);
            mou_mesh::vertex_normals(&self.asset.topology, &self.positions, &mut self.normals);
            {
                let _span = tracing::trace_span!("bvh_refit").entered();
                self.bvh.refit(&self.asset.topology, &self.positions);
            }
            self.bounds = Aabb::from_points(&self.positions);
            self.inputs = Some(target);
            self.skin_revision = self.skin_revision.wrapping_add(1);
        }
        if !same_form {
            self.update_form(form);
        }
        if under != self.under {
            self.under.clear();
            self.under.extend_from_slice(under);
            self.level.clear();
        }
        self.update_ease(ease_mm, hold_at, in_gesture);
        self.refresh_references();
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// The form node: the tailoring form of the skin, or the skin itself at `form == 0`.
    fn update_form(&mut self, form: f32) {
        self.form = form;
        self.on_form = false;
        self.form_stats = FormStats::default();
        if form > 0.0
            && let Some(stencil) = &self.stencil
        {
            let _span = tracing::debug_span!("form").entered();
            self.form_stats = apply_form(
                stencil,
                &self.positions,
                form,
                &mut self.form_ws,
                &mut self.form_positions,
            );
            let topo = &self.asset.topology;
            mou_mesh::vertex_normals(topo, &self.form_positions, &mut self.form_normals);
            {
                let _span = tracing::trace_span!("bvh_refit").entered();
                self.form_bvh.refit(topo, &self.form_positions);
            }
            self.on_form = true;
        }
        self.form_revision = self.form_revision.wrapping_add(1);
    }

    /// The ease node: the working surface is the ease applied to the surface under it (the
    /// form, or the skin), keyed by `form_revision` and `ease_mm`; at no ease it is that
    /// surface itself, with no copy and no computation. The ease field follows the surface
    /// under it, never the ease: a drag of the ease never rebuilds it; `in_gesture`, an older
    /// field is kept (M3-d R2).
    ///
    /// With `hold_at` (a garment that hangs from the waist, or from the bust, M8) the ease is
    /// held there and full lower down ([`WaistHold`]).
    fn update_ease(&mut self, ease_mm: f32, hold_at: Option<HoldAt>, in_gesture: bool) {
        self.ease_mm = ease_mm;
        self.hold_at = hold_at;
        self.on_ease = false;
        self.ease_gain_mm = [0.0; 3];
        self.ease_stats = EaseStats::default();
        if ease_mm <= 0.0 {
            return;
        }
        let _span = tracing::debug_span!("ease").entered();
        if !(in_gesture && self.ease_field_for.is_some()) {
            self.refresh_ease_field();
        }
        let (base, base_normals) = if self.on_form {
            (&self.form_positions, &self.form_normals)
        } else {
            (&self.positions, &self.normals)
        };
        // The cloth of a leg falls straight past the knee and the calf: in full on the form, not
        // at all on the skin.
        let easing = Easing {
            asset: &self.asset,
            field: &self.ease_field,
            legs: self.legs.as_ref(),
            leg_amount: self.form * leg_amount(ease_mm),
            base,
            normals: base_normals,
            mm: ease_mm,
        };
        // The surface of the lowest garment, which is the one there is but for garments apart.
        let lowest = self.under.first().map_or(hold_at, |under| under.hold);
        self.ease_stats = easing.apply(lowest, &mut self.legs_ws, &mut self.ease_positions);
        // Zero on the bodies of the sizes; a body that leaves a fold gets no other word of it
        // than a piece that may come out `Flipped` (review M3-d-1, m2). `held` is not: the
        // clefts (under the arm) hold a few hundred vertices on every body, and it is only
        // said with a fold. Only out of a gesture, where the field is the one of this shape
        // and a drag does not repeat the warning at every frame.
        let (stats, field) = (self.ease_stats, self.ease_field_stats);
        if !in_gesture && (stats.folded_mm2 > 0.0 || field.folds_left > 0) {
            tracing::warn!(
                ease_mm,
                folded_mm2 = stats.folded_mm2,
                held = stats.held,
                folds_left = field.folds_left,
                "the ease turns part of the body over"
            );
        }
        let topo = &self.asset.topology;
        if !self.under.is_empty() {
            // The surfaces of the garments above, each whole, then the working surface over to
            // them above the lowest (module docs, "A body for each garment").
            let _span = tracing::debug_span!("ease_apart").entered();
            let count = self.under.len();
            while self.apart.len() < count {
                self.apart.push(Shape {
                    positions: self.ease_positions.clone(),
                    normals: self.ease_normals.clone(),
                    bvh: self.ease_bvh.clone(),
                });
            }
            let holds = self.under[1..].iter().map(|under| under.hold);
            let holds = holds.chain(std::iter::once(hold_at));
            for (shape, hold) in self.apart.iter_mut().zip(holds) {
                easing.apply(hold, &mut self.legs_ws, &mut shape.positions);
                mou_mesh::vertex_normals(topo, &shape.positions, &mut shape.normals);
                let _span = tracing::trace_span!("bvh_refit").entered();
                shape.bvh.refit(topo, &shape.positions);
            }
            if self.level.is_empty() {
                levels(&self.asset, &self.under, &mut self.level, &mut self.bound);
            }
            for (v, &level) in self.level.iter().enumerate() {
                if level > 0.0 {
                    // Whole numbers of garments are small: the cast is exact.
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let garment = (level.floor() as usize).min(count);
                    let share = (level - level.floor()).clamp(0.0, 1.0);
                    let at = |g: usize| match g.checked_sub(1) {
                        Some(above) => self.apart[above.min(count - 1)].positions[v],
                        None => self.ease_positions[v],
                    };
                    let from = at(garment);
                    self.ease_positions[v] = if share > 0.0 {
                        from + (at(garment + 1) - from) * share
                    } else {
                        from
                    };
                }
            }
        }
        mou_mesh::vertex_normals(topo, &self.ease_positions, &mut self.ease_normals);
        {
            let _span = tracing::trace_span!("bvh_refit").entered();
            self.ease_bvh.refit(topo, &self.ease_positions);
        }
        // The gains on the rings of the bust, the waist and the hips (`AvatarView.easeGainMm`):
        // their length on the surface with the ease less that on the surface under it.
        let refs = &self.asset.refs;
        let eased = &self.ease_positions;
        self.ease_gain_mm = EASE_GAIN_RINGS.map(|key| {
            refs.line(key).map_or(0.0, |ring| {
                let gain = ring.length(topo, eased) - ring.length(topo, base);
                // A few millimetres: f32 holds them.
                #[allow(clippy::cast_possible_truncation)]
                let gain = gain as f32;
                gain
            })
        });
        self.on_ease = true;
    }

    /// The ease field of the surface under the ease as it is, rebuilt if it is that of an
    /// older one; `true` if it was. A part of the ease node ([`BodyScene::update`]), and of a
    /// slice of its own on a service engine, which brings the shape first without ease.
    pub(crate) fn refresh_ease_field(&mut self) -> bool {
        if self.ease_field_for == Some(self.form_revision) {
            return false;
        }
        // The radius of the empty sphere depends on the shape, not on the ease. The first
        // call builds the tree of the workspace (allocates, once per body).
        let _span = tracing::debug_span!("ease_field_rebuild").entered();
        let base = if self.on_form {
            &self.form_positions
        } else {
            &self.positions
        };
        self.ease_field_stats = self
            .ease_field
            .rebuild(&self.asset, base, &mut self.ease_ws);
        self.ease_field_for = Some(self.form_revision);
        true
    }

    /// The working surface, which the curves lie on (`mou-geodesic`): the tailoring form, or
    /// the skin at `form == 0`. See the [module docs](self).
    pub fn surface(&self) -> BodySurface<'_> {
        BodySurface {
            topo: &self.asset.topology,
            pos: self.positions(),
            normals: self.normals(),
            bvh: self.bvh(),
        }
    }

    /// The amount of tailoring form of the current shape, in `[0, 1]` (D42).
    pub fn form(&self) -> f32 {
        self.form
    }

    /// Whether the surface under the ease is the tailoring form (`form > 0`), not the skin.
    /// Without ease that surface is the working surface.
    pub fn on_form(&self) -> bool {
        self.on_form
    }

    /// The ease of the current shape, mm, in `[0, EASE_MAX_MM]`.
    pub fn ease_mm(&self) -> f32 {
        self.ease_mm
    }

    /// Whether the working surface is the one with the ease (`ease_mm > 0`), not the form or
    /// the skin under it.
    pub fn on_ease(&self) -> bool {
        self.on_ease
    }

    /// What the ease adds to the girths of the working surface at the bust, the waist and the
    /// hips, mm (`AvatarView.easeGainMm`); all 0 at no ease.
    pub fn ease_gain_mm(&self) -> [f32; 3] {
        self.ease_gain_mm
    }

    /// The mean heights of the lines of those three girths, mm.
    pub fn ease_heights(&self) -> [f32; 3] {
        EASE_GAIN_RINGS.map(|key| {
            let ring = self.asset.refs.line(key).map_or(&[][..], |r| &r.points);
            let (topo, pos) = (&self.asset.topology, self.positions());
            let sum: f32 = ring.iter().map(|p| p.position(topo, pos).y).sum();
            #[expect(clippy::cast_precision_loss, reason = "some hundreds of points")]
            let count = ring.len().max(1) as f32;
            sum / count
        })
    }

    /// What the ease did to the surface under it; zero without ease.
    pub fn ease_stats(&self) -> EaseStats {
        self.ease_stats
    }

    /// What the last rebuild of the ease field found on the surface under the ease (its
    /// shape may be older than the current one in a gesture); zero before the first.
    pub fn ease_field_stats(&self) -> EaseFieldStats {
        self.ease_field_stats
    }

    /// What the form did to the skin of the current shape; zero on the skin.
    pub fn form_stats(&self) -> FormStats {
        self.form_stats
    }

    /// Bounds of the skin of the current shape, mm. (The form moves vertices out to the
    /// convex hull of their level section: within the box of the skin but for rounding.)
    pub fn bounds(&self) -> Aabb {
        self.bounds
    }

    /// Grows by one (wrapping) every time the shape changes; 0 for the neutral shape.
    pub fn revision(&self) -> u32 {
        self.revision
    }

    /// Grows by one (wrapping) every time the skin changes ([`BodyScene::skin_positions`]),
    /// never with the form or the ease alone; 0 for the neutral shape. What is built from the
    /// skin alone keys on it (the distance field of the garment, M4-T17).
    pub fn skin_revision(&self) -> u32 {
        self.skin_revision
    }

    /// The working memory of the ease field of `other`, if it has built a field: its lists and
    /// the tree of its surface under the ease, which the first field of this scene then
    /// refits instead of building (some 4 ms, D122). The field depends only on the body and
    /// the surface: a tree built on another shape of the same topology gives it to the bit
    /// (the check of the sizes refits one size after the other). The workspace of a scene of
    /// another body is taken and set aside at the first rebuild, as any other.
    pub(crate) fn share_ease_workspace(&mut self, other: &BodyScene) {
        if other.ease_field_for.is_some() && self.ease_field_for.is_none() {
            self.ease_ws.clone_from(&other.ease_ws);
        }
    }

    /// Makes the workspace of the ease field ready for a first field that has not been
    /// built yet: its lists and its tree, a copy of the tree of the skin, which the field then
    /// refits (D148). For a slice of its own on a service engine: building the tree is about
    /// half of a first field (3.4 ms of 7). The field comes out the same to the bit
    /// (`mou_mesh::body::EaseWorkspace::prepare`). `true` if it did anything; nothing, and
    /// no allocation, once there is a field or the workspace is ready.
    pub(crate) fn prepare_ease_workspace(&mut self) -> bool {
        if self.ease_field_for.is_some() {
            return false;
        }
        let _span = tracing::debug_span!("ease_workspace").entered();
        self.ease_ws.prepare(&self.asset, &self.bvh)
    }

    /// The body asset: topology, neutral shape, references.
    pub fn asset(&self) -> &BodyAsset {
        &self.asset
    }

    /// The zone of face `face` (D33); [`FaceZone::NONE`] for a face the body does not have.
    pub fn zone(&self, face: FaceId) -> FaceZone {
        self.asset
            .zones
            .get(face.index())
            .copied()
            .unwrap_or(FaceZone::NONE)
    }

    pub fn topology(&self) -> &Topology {
        &self.asset.topology
    }

    /// One position per vertex of the working surface, mm.
    pub fn positions(&self) -> &[Vec3A] {
        working_positions(
            self.on_ease,
            self.on_form,
            &self.ease_positions,
            &self.form_positions,
            &self.positions,
        )
    }

    /// One unit normal per vertex of the working surface.
    pub fn normals(&self) -> &[Vec3A] {
        working_positions(
            self.on_ease,
            self.on_form,
            &self.ease_normals,
            &self.form_normals,
            &self.normals,
        )
    }

    /// The BVH of the working surface.
    pub fn bvh(&self) -> &Bvh {
        if self.on_ease {
            &self.ease_bvh
        } else if self.on_form {
            &self.form_bvh
        } else {
            &self.bvh
        }
    }

    /// One position per vertex of the surface under the ease, mm: the tailoring form, or the
    /// skin at `form == 0`. Without ease it is the working surface. The body is drawn opaque
    /// as this whatever the ease, which is drawn as a translucent shell around it (M4-T33).
    pub fn base_positions(&self) -> &[Vec3A] {
        working_positions(
            false,
            self.on_form,
            &self.ease_positions,
            &self.form_positions,
            &self.positions,
        )
    }

    /// One unit normal per vertex of the surface under the ease.
    pub fn base_normals(&self) -> &[Vec3A] {
        working_positions(
            false,
            self.on_form,
            &self.ease_normals,
            &self.form_normals,
            &self.normals,
        )
    }

    /// One position per vertex of the skin, mm: the body as it is, under the form.
    pub fn skin_positions(&self) -> &[Vec3A] {
        &self.positions
    }

    /// One unit normal per vertex of the skin.
    pub fn skin_normals(&self) -> &[Vec3A] {
        &self.normals
    }

    /// The morph weights of the current shape (derived, never saved).
    pub fn weights(&self) -> &MorphWeights {
        &self.weights
    }

    /// Value of `key` measured on the current shape, mm; NaN if it cannot be measured.
    pub fn actual_mm(&self, key: Measurement) -> f64 {
        self.fit.achieved_mm[key.to_mesh().index()]
    }

    /// `true` if the current shape has `key` within [`REACHED_TOLERANCE_MM`] of what was asked.
    pub fn reached(&self, key: Measurement) -> bool {
        // NaN (a measurement that cannot be taken) is not reached.
        self.fit.residual_mm[key.to_mesh().index()].abs() <= REACHED_TOLERANCE_MM
    }

    /// The reference line `key` on the working surface.
    pub fn ref_line(&self, key: RefLineKey) -> Polyline<'_> {
        let points = match key.to_mesh() {
            Some(key) => self.refs.line(key),
            None => self.limbs.points(key),
        };
        Polyline {
            points,
            closed: key.is_closed(),
        }
    }

    /// The path of the reference line `key` on the body, the same at every size; `None` if the
    /// body does not have it.
    pub fn ref_path(&self, key: RefLineKey) -> Option<&SurfacePath> {
        match key.to_mesh() {
            Some(key) => self.asset.refs.line(key),
            None => self.limbs.path(key),
        }
    }

    /// What the measurement `key` measures, on the working surface: the ring of a girth, the
    /// path of the shoulders, the shoulder–elbow–wrist line of the arm, a vertical segment
    /// for the stature and the rise.
    pub fn measure_line(&self, key: Measurement) -> Polyline<'_> {
        Polyline {
            points: slice(&self.measure_points, &self.measure_ends, key.index()),
            closed: self.measure_closed[key.index()],
        }
    }

    /// The placements by the references (`mou_mesh::body::place`) on the working surface:
    /// the points a sketch names by a reference line or a crossing (M6-T03).
    pub fn placer(&self) -> Placer<'_> {
        Placer::new(&self.asset.topology, &self.asset.refs, &self.refs)
    }

    /// Position of the landmark `key` on the working surface, mm.
    pub fn landmark(&self, key: LandmarkKey) -> Vec3A {
        self.refs.landmark(key.to_mesh())
    }

    /// Position of the landmark `key` on the skin, mm, whatever the form and the ease; `None`
    /// for a body without it.
    pub fn skin_landmark(&self, key: LandmarkKey) -> Option<Vec3A> {
        let at = self.asset.refs.landmark(key.to_mesh())?;
        Some(at.position(&self.asset.topology, self.skin_positions()))
    }

    /// The point of the body an anchor names, or `None` if its face is not a face of the body
    /// or its coordinates are outside the triangle.
    pub fn surface_point(&self, at: Anchor) -> Option<SurfacePoint> {
        if at.face >= self.asset.topology.face_count() {
            return None;
        }
        SurfacePoint::new(FaceId(at.face), [at.u, at.v])
    }

    /// First point of the working surface along `ray` within the distance `t_max`
    /// (`f32::INFINITY` for no limit); both sides of a face count (see
    /// [`RayHit::front_facing`]). Never allocates.
    pub fn raycast(&self, ray: &Ray, t_max: f32) -> Option<RayHit> {
        self.bvh()
            .raycast(&self.asset.topology, self.positions(), ray, t_max)
    }

    /// [`BodyScene::raycast`] on the surface of `garment` ([`BodyScene::surface_of`]).
    pub fn raycast_on(&self, garment: u32, ray: &Ray, t_max: f32) -> Option<RayHit> {
        let surface = self.surface_of(garment);
        surface.bvh.raycast(surface.topo, surface.pos, ray, t_max)
    }

    /// Tests only: forgets the stencil, as for a body without a trunk: from now on the working
    /// surface is the skin whatever the form, as in the engine before M2-F04.
    #[cfg(test)]
    pub(crate) fn drop_form(&mut self) {
        self.stencil = None;
        self.on_form = false;
        self.form_stats = FormStats::default();
        self.form_revision = self.form_revision.wrapping_add(1);
        self.update_ease(self.ease_mm, self.hold_at, false);
        self.refresh_references();
        self.revision = self.revision.wrapping_add(1);
    }

    /// Rewrites landmarks, reference polylines and measurement polylines from the positions
    /// of the working surface. Allocates only the first time.
    fn refresh_references(&mut self) {
        let topo = &self.asset.topology;
        let refs = &self.asset.refs;
        let pos = working_positions(
            self.on_ease,
            self.on_form,
            &self.ease_positions,
            &self.form_positions,
            &self.positions,
        );
        self.refs.refresh(refs, topo, pos);
        self.limbs.refresh(topo, pos);

        self.measure_points.clear();
        let landmark = |key: mou_mesh::body::LandmarkKey| self.refs.landmark(key);
        for key in Measurement::ALL {
            let mut closed = false;
            match self.asset.measures.get(key.to_mesh()) {
                MeasureDef::HullGirth { line } => {
                    closed = line.is_closed();
                    self.measure_points.extend_from_slice(self.refs.line(*line));
                }
                MeasureDef::PathLength { path } => {
                    closed = path.closed;
                    self.measure_points
                        .extend(path.points.iter().map(|p| p.position(topo, pos)));
                }
                MeasureDef::Polyline { points } => {
                    self.measure_points
                        .extend(points.iter().map(|&k| landmark(k)));
                }
                MeasureDef::Drop { from, to } => {
                    // A vertical segment from the mean height of the line down to the landmark.
                    let line = self.ref_line(RefLineKey::from_mesh(*from)).points;
                    let to = landmark(*to);
                    let mean = mean_height(line);
                    self.measure_points.push(Vec3A::new(to.x, mean, to.z));
                    self.measure_points.push(to);
                }
                MeasureDef::Height => {
                    let top = landmark(mou_mesh::body::LandmarkKey::TopOfHead);
                    let sole = landmark(mou_mesh::body::LandmarkKey::Sole);
                    self.measure_points.push(top);
                    self.measure_points.push(Vec3A::new(top.x, sole.y, top.z));
                }
            }
            self.measure_closed[key.index()] = closed;
            self.measure_ends[key.index()] = end(&self.measure_points);
        }
    }
}

/// The buffer of the working surface among those of the ease, the form and the skin.
fn working_positions<'a>(
    on_ease: bool,
    on_form: bool,
    ease: &'a [Vec3A],
    form: &'a [Vec3A],
    skin: &'a [Vec3A],
) -> &'a [Vec3A] {
    if on_ease {
        ease
    } else if on_form {
        form
    } else {
        skin
    }
}

/// What the ease adds round the waist at most, mm, on a garment that hangs from it (M8).
///
/// Measured on the trousers and the straight skirt of `tests/golden/`, eases of 10 and 20 mm,
/// the nine sizes (`band_rest.rs`, `the_table_of_the_hold_at_the_waist`): at 5 mm the waist
/// moves by 0.6 mm at the most, at rest and after a pull. It does not go down little by little
/// with more: at 7 it still holds within 5 mm, at 7.5 the skirt at 38 stays up until its hem is
/// pulled, then slides 32 mm; at 10 the two smallest sizes slide 23 to 37 mm by themselves.
pub const WAIST_EASE_GIRTH_MM: f32 = 5.0;

/// What the ease adds round the bust at most, mm, on a garment that hangs from it, without
/// straps (M8) or over one shoulder.
///
/// None: measured on a bodice, a sheath and a dress with a rim 25 mm over the bust line, eases of
/// 10 and 20 mm, the nine sizes (`strapless_rest.rs`), the rim then moves by 2.6 mm at the most. At
/// 2.5 mm the bodice at 54 slides 74 mm with an ease of 20, at 5 the smallest sizes slide off.
///
/// The dress on one shoulder goes down by 3.0 to 5.6 mm with eases of 5 to 20 mm. Its strap would
/// bear some ease, 5 mm for 1 to 2 mm more: not worth a second number.
pub const BUST_EASE_GIRTH_MM: f32 = 0.0;

/// The rings whose gains [`BodyScene::ease_gain_mm`] gives, in its order.
const EASE_GAIN_RINGS: [mou_mesh::body::RefLineKey; 3] = [
    mou_mesh::body::RefLineKey::Bust,
    mou_mesh::body::RefLineKey::Waist,
    mou_mesh::body::RefLineKey::Hips,
];

/// On an arm, a hand or the head: over every garment that is under another.
const AWAY: FaceZone = FaceZone::HEAD.union(FaceZone::HAND).union(FaceZone::ARM);

/// The ease of a garment on the surface under it: what [`BodyScene::update_ease`] applies once
/// for each garment.
struct Easing<'a> {
    asset: &'a BodyAsset,
    field: &'a EaseField,
    legs: Option<&'a LegStencil>,
    /// How much of the legs of the garment there is (`mou_mesh::body::legs`).
    leg_amount: f32,
    /// The surface under the ease, and its normals.
    base: &'a [Vec3A],
    normals: &'a [Vec3A],
    /// The ease, mm, above 0.
    mm: f32,
}

impl Easing<'_> {
    /// Writes into `out` the surface with the ease of a garment held at `hold_at`, or with the
    /// whole ease, and the legs of the garment on it. Allocates nothing.
    fn apply(
        &self,
        hold_at: Option<HoldAt>,
        legs_ws: &mut LegWorkspace,
        out: &mut [Vec3A],
    ) -> EaseStats {
        let girth_mm = hold_at.map(|at| match at {
            HoldAt::Waist(_) => WAIST_EASE_GIRTH_MM,
            HoldAt::Bust(_) => BUST_EASE_GIRTH_MM,
        });
        #[cfg(feature = "test-util")]
        let girth_mm = test_util::waist_girth().or(girth_mm);
        let at = hold_at.unwrap_or(HoldAt::Waist(0.0));
        let hold = girth_mm.and_then(|mm| WaistHold::at(self.asset, self.base, mm, at));
        let stats = apply_ease(
            self.field,
            self.base,
            self.normals,
            self.mm,
            hold.as_ref(),
            out,
        );
        if let Some(legs) = self.legs {
            apply_legs(legs, self.leg_amount, legs_ws, self.normals, out);
        }
        stats
    }
}

/// Writes into `level`, per vertex of the body of `asset`, the garment whose surface the working
/// surface is there (module docs, "A body for each garment"), for the garments `under` another:
///
/// - by height on the neutral body, one more for each strip the vertex is over, by
///   [`APART_RAMP_MM`] from [`LINE_RISE_MM`] over the top line of the garment under the strip;
/// - the garment on top on the arms, the hands and the head;
/// - a face of the trunk or of a leg with a vertex lower than [`LINE_RISE_MM`] over the top
///   line of a garment may be of that garment, and is of it whole: its vertices are of no
///   garment above (`bound`, per vertex, the scratch of this function);
/// - and so are the vertices of the faces round those: the normal of a vertex of the garment
///   is then that of its surface too, to the bit.
///
/// Allocates the first time.
fn levels(asset: &BodyAsset, under: &[Under], level: &mut Vec<f32>, bound: &mut Vec<f32>) {
    let heights = &asset.neutral;
    level.clear();
    level.extend(heights.iter().map(|p| {
        let over = |strip: &Under| {
            let t = ((p.y - strip.top - LINE_RISE_MM) / APART_RAMP_MM).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        under.iter().map(over).sum::<f32>()
    }));
    #[expect(clippy::cast_precision_loss, reason = "a few garments")]
    let on_top = under.len() as f32;
    bound.clear();
    bound.resize(heights.len(), on_top);
    let faces = || asset.topology.triangles().iter().zip(&asset.zones);
    let trunk = || faces().filter(|(_, zone)| !zone.intersects(AWAY));
    for (tri, _) in faces().filter(|(_, zone)| zone.intersects(AWAY)) {
        for v in *tri {
            level[v as usize] = on_top;
        }
    }
    for (tri, _) in trunk() {
        let corners = (*tri).map(|v| v as usize);
        let low = corners.iter().map(|&v| heights[v].y);
        let low = low.fold(f32::MAX, f32::min);
        // The lowest garment whose top line may cross the face.
        let over = |strip: &&Under| low > strip.top + LINE_RISE_MM;
        #[expect(clippy::cast_precision_loss, reason = "a few garments")]
        let garment = under.iter().filter(over).count() as f32;
        for v in corners {
            bound[v] = bound[v].min(garment);
        }
    }
    for (tri, _) in trunk() {
        let corners = (*tri).map(|v| v as usize);
        let garment = corners.iter().map(|&v| bound[v]).fold(on_top, f32::min);
        for v in corners {
            level[v] = level[v].min(garment);
        }
    }
}

/// The ease applied to the surface under it (`base`, with its unit normals), `mm > 0`, into
/// `out` (as long as `base`): the one place where the ease of the working surface is
/// computed, [`mou_mesh::body::apply_ease`], or [`apply_ease_held`] with a `hold` at the
/// waist, with the field of `BodyScene::update_ease` (the field's own directions, not the
/// normals of the scene). Never allocates.
///
/// With the feature `test-util` and `test_util::set_probe_ease` on, a uniform offset of `mm`
/// along `normals` instead (M3-T31a): a function of its own, for the tests that prove that
/// everything on the body follows the ease whatever the function.
fn apply_ease(
    field: &EaseField,
    base: &[Vec3A],
    normals: &[Vec3A],
    mm: f32,
    hold: Option<&WaistHold>,
    out: &mut [Vec3A],
) -> EaseStats {
    #[cfg(feature = "test-util")]
    if test_util::probe_ease() {
        for ((o, &p), &n) in out.iter_mut().zip(base).zip(normals) {
            *o = p + n * mm;
        }
        return EaseStats {
            max_mm: mm,
            ..EaseStats::default()
        };
    }
    let _ = normals;
    match hold {
        Some(hold) => apply_ease_held(field, base, mm, hold, out),
        None => mou_mesh::body::apply_ease(field, base, mm, out),
    }
}

/// Hooks for the tests of the crate and of its users (feature `test-util`).
#[cfg(feature = "test-util")]
pub mod test_util {
    use std::cell::Cell;

    thread_local! {
        static PROBE_EASE: Cell<bool> = const { Cell::new(false) };
        static WAIST_GIRTH: Cell<Option<f32>> = const { Cell::new(None) };
    }

    /// From now on, in every engine updated on this thread, the ease is held at the waist
    /// (`mou_mesh::body::WaistHold`) with `girth_mm` round it at most, whatever the garment;
    /// `None` leaves it to the engine. No key holds it: set it before the garment is loaded.
    pub fn set_waist_girth(girth_mm: Option<f32>) {
        WAIST_GIRTH.with(|girth| girth.set(girth_mm));
    }

    pub(super) fn waist_girth() -> Option<f32> {
        WAIST_GIRTH.with(Cell::get)
    }

    /// From now on, in every engine updated on this thread (a test runs on one of its own),
    /// the ease of the working surface is a uniform offset of `ease_mm` along the normals of
    /// the surface under it, not the ease of `mou_mesh::body::ease` (M3-T31a): a function of
    /// another shape, to see a mistake in the keys of the ease that the true one would hide.
    /// At no ease nothing changes: the working surface is the form, as always.
    pub fn set_probe_ease(on: bool) {
        PROBE_EASE.with(|probe| probe.set(on));
    }

    pub(super) fn probe_ease() -> bool {
        PROBE_EASE.with(Cell::get)
    }
}

/// Run `index` of points stored back to back with the given ends.
fn slice<'a>(points: &'a [Vec3A], ends: &[u32], index: usize) -> &'a [Vec3A] {
    let start = index.checked_sub(1).map_or(0, |prev| ends[prev] as usize);
    &points[start..ends[index] as usize]
}

/// Length of `points` as a run end; a body has far fewer than 2^32 points.
fn end(points: &[Vec3A]) -> u32 {
    u32::try_from(points.len()).unwrap_or(u32::MAX)
}

/// Mean `y` of the points; NaN for none.
fn mean_height(points: &[Vec3A]) -> f32 {
    let sum: f32 = points.iter().map(|p| p.y).sum();
    // A line has far fewer than 2^24 points: the count is exact in f32.
    #[allow(clippy::cast_precision_loss)]
    let count = points.len() as f32;
    sum / count
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use glam::Vec3A;

    use crate::lines::NodeId;
    use crate::scene::hang::Under;
    use crate::{Anchor, Command, Edit, Engine, GestureId, Mode, PatternView};

    const GOLDEN: [&str; 2] = [
        include_str!("../../../../tests/golden/gonna/project.json"),
        include_str!("../../../../tests/golden/corpetto/project.json"),
    ];

    /// A reference garment at `size` with the tailoring form `form`, in the pattern mode,
    /// every curve exact and every piece flattened; `stencil: false` for an engine whose
    /// body has no form at all.
    fn garment(json: &str, size: u32, form: f32, stencil: bool) -> Engine {
        let mut engine = Engine::new();
        if !stencil {
            engine.scene_mut().body.drop_form();
        }
        engine.submit(Command::LoadDocument {
            json: json.to_owned(),
        });
        engine.submit(Command::Edit {
            edit: Edit::SetForm { amount: form },
            gesture: None,
        });
        engine.submit(Command::ApplySize {
            size,
            gesture: GestureId(1),
        });
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        engine.settle();
        engine
    }

    fn bits(points: &[Vec3A]) -> Vec<[u32; 3]> {
        points
            .iter()
            .map(|p| p.to_array().map(f32::to_bits))
            .collect()
    }

    /// Everything derived from the body: the working surface, the curves, the cut mesh and
    /// the table with its outlines.
    fn derived(engine: &Engine) -> (Vec<[u32; 3]>, String, String, PatternView, Vec<u32>) {
        let scene = engine.scene();
        let mut paths = String::new();
        for c in scene.curves.curves() {
            let points = bits(c.polyline().points);
            write!(paths, "{:?} {points:?}", c.path().path).expect("a string takes it");
        }
        let mut table = scene.pattern.view().clone();
        table.revision = 0;
        (
            bits(scene.body.positions()),
            paths,
            format!("{:?}", scene.pieces.mesh()),
            table,
            engine
                .pattern_geometry()
                .iter()
                .map(|v| v.to_bits())
                .collect(),
        )
    }

    /// Criterion 4 of the plan: at `form = 0` the engine is the one without a form, bit for
    /// bit: body, curves, cut mesh, outlines and table. (Checked once against the engine
    /// before M2-F04 as well: `docs/DECISIONS.md`, "M2-F04".)
    #[test]
    fn at_form_zero_everything_is_the_engine_without_a_form() {
        for json in GOLDEN {
            for size in [38, 54] {
                let skin = garment(json, size, 0.0, true);
                let body = &skin.scene().body;
                assert!(!body.on_form());
                // No copy: the working surface is the skin.
                assert!(std::ptr::eq(body.positions(), body.skin_positions()));
                assert_eq!(body.form_stats(), mou_mesh::body::FormStats::default());
                let none = garment(json, size, 1.0, false);
                assert!(derived(&skin) == derived(&none), "size {size}");
                assert_eq!(skin.scene().pattern.view().pieces.len(), 2);
            }
        }
    }

    /// At `form = 1` the curves lie on the form: every point of every path is where the
    /// form puts it, and the centre front of the bodice, which on the skin goes into the
    /// hollow between the breasts, stands off the skin there.
    #[test]
    fn at_form_one_the_paths_lie_on_the_form() {
        let engine = garment(GOLDEN[1], 54, 1.0, true);
        let body = &engine.scene().body;
        assert!(body.on_form());
        assert!(body.form_stats().max_lift_mm > 20.0);
        let topo = body.topology();
        let mut lifted = 0.0_f32;
        for curve in engine.scene().curves.curves() {
            let path = &curve.path().path;
            for (p, &at) in path.points.iter().zip(curve.polyline().points) {
                let on_form = p.position(topo, body.positions());
                assert_eq!(
                    on_form.to_array().map(f32::to_bits),
                    at.to_array().map(f32::to_bits)
                );
                let on_skin = p.position(topo, body.skin_positions());
                lifted = lifted.max(on_form.distance(on_skin));
            }
        }
        // Between the breasts of the 54 the form stands 38 mm off the skin (`docs/DECISIONS.md`,
        // "M2-F01").
        assert!(lifted > 20.0, "{lifted}");
    }

    fn body_at(size: u32) -> (super::BodyScene, crate::Measurements) {
        let bytes = crate::assets::base_body(crate::doc::DEFAULT_BASE_BODY).expect("built in");
        let asset = mou_mesh::body::BodyAsset::decode(bytes).expect("valid asset");
        let row = mou_mesh::body::SizeRow::of(size).expect("a size of the table");
        let m = crate::Measurements::from_array(row.measurements()).expect("in range");
        (super::BodyScene::new(asset), m)
    }

    /// How far the working surface may be from the segment between two surfaces, mm.
    const BETWEEN_MM: f32 = 1e-3;

    type Case = Result<(), proptest::test_runner::TestCaseError>;

    /// The working surface of `apart`, whose garments under another are `under`, against
    /// `each` garment alone, from the lowest: that of the lowest on every vertex of a face of
    /// the trunk with a vertex under its top line or [`super::LINE_RISE_MM`] over it, with the
    /// normal of that garment alone, `lowest_normals`; that of the garment on top on the arms,
    /// the hands and the head; and everywhere between the surfaces of two garments next to
    /// each other.
    fn working_surface(
        apart: &super::BodyScene,
        under: &[Under],
        each: &[Vec<Vec3A>],
        lowest_normals: &[Vec3A],
    ) -> Case {
        use proptest::prelude::*;

        let (asset, count) = (apart.asset(), under.len());
        let (heights, working) = (&asset.neutral, apart.positions());
        let faces = || asset.topology.triangles().iter().zip(&asset.zones);
        // A vertex where an arm joins the trunk is of the trunk.
        let mut on_trunk = vec![false; heights.len()];
        for (tri, _) in faces().filter(|(_, zone)| !zone.intersects(super::AWAY)) {
            for v in *tri {
                on_trunk[v as usize] = true;
            }
        }
        for (tri, zone) in faces() {
            let corners = tri.map(|v| v as usize);
            let low = (corners.iter().map(|&v| heights[v].y)).fold(f32::MAX, f32::min);
            let away = zone.intersects(super::AWAY);
            for v in corners {
                let garment = if away {
                    (!on_trunk[v]).then_some(count)
                } else {
                    (low <= under[0].top + super::LINE_RISE_MM).then_some(0)
                };
                if let Some(garment) = garment {
                    prop_assert_eq!(bits(&working[v..=v]), bits(&each[garment][v..=v]));
                }
                if garment == Some(0) {
                    let normal = &apart.normals()[v..=v];
                    prop_assert_eq!(bits(normal), bits(&lowest_normals[v..=v]));
                }
            }
        }
        for (v, &level) in apart.level.iter().enumerate() {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let (from, to) = (level.floor() as usize, level.ceil() as usize);
            prop_assert!(to <= count, "{level}");
            let (a, b, p) = (each[from][v], each[to][v], working[v]);
            let off = a.distance(p) + p.distance(b) - a.distance(b);
            prop_assert!(off <= BETWEEN_MM, "vertex {v} at {level}: {off} mm off");
        }
        Ok(())
    }

    /// Which garment a point of `apart` is of: the middle of one face in seven is of the
    /// garment whose strips it is between, a line through the lowest garment and the highest
    /// is of none. Returns a point of the highest.
    fn garment_of_a_point(apart: &super::BodyScene, under: &[Under]) -> Result<Anchor, String> {
        let (asset, count) = (apart.asset(), under.len());
        let mut seen = vec![None; count + 1];
        for (face, zone) in asset.zones.iter().enumerate().step_by(7) {
            let at = Anchor {
                face: u32::try_from(face).expect("a face"),
                u: 0.25,
                v: 0.25,
            };
            let point = apart.surface_point(at).expect("on the body");
            let height = point.position(&asset.topology, &asset.neutral).y;
            let wanted = if zone.intersects(super::AWAY) {
                count
            } else {
                under.iter().filter(|strip| height >= strip.above).count()
            };
            let two = [NodeId(1), NodeId(2)];
            let found = [apart.garment_at(at), apart.garment_of(&two, &[at, at])];
            if found.map(|garment| garment as usize) != [wanted; 2] {
                return Err(format!("face {face}: {found:?} for {wanted}"));
            }
            seen[wanted] = Some(at);
        }
        let [Some(lowest), .., Some(highest)] = seen[..] else {
            return Err("no point of the lowest or of the highest".to_owned());
        };
        if apart.garment_of(&[NodeId(1), NodeId(2)], &[lowest, highest]) != 0
            || apart.garment_of(&[], &[]) != 0
        {
            return Err("a line of two garments, or of no node".to_owned());
        }
        Ok(highest)
    }

    /// Garments apart (module docs, "A body for each garment"), whatever the size, the form,
    /// the ease, the strips between the garments and where each is held:
    ///
    /// - the surface of every garment above the lowest is the working surface of a body with
    ///   that garment alone, to the bit, and so are its normals;
    /// - the working surface is that of the lowest garment where its faces are, that of the
    ///   garment on top on the arms, and between two garments elsewhere (`working_surface`);
    /// - a point is of the garment whose strips it is between (`garment_of_a_point`);
    /// - the same inputs again change nothing, and without garments under it, or without
    ///   ease, the garment on top has the body it has alone.
    #[test]
    fn each_garment_apart_has_the_surface_it_has_alone() {
        use mou_mesh::body::{HoldAt, bust_and_waist, waist_and_hips};
        use proptest::prelude::*;
        use proptest::test_runner::{Config, TestRunner};

        let bodies = std::cell::RefCell::new([38, 44, 54].map(|size| {
            let ((apart, m), (alone, _)) = (body_at(size), body_at(size));
            (apart, alone, m)
        }));
        let hold = || {
            let drop = || 0.0..0.6_f32;
            prop_oneof![
                Just(None),
                drop().prop_map(|drop| Some(HoldAt::Waist(drop))),
                drop().prop_map(|drop| Some(HoldAt::Bust(drop))),
            ]
        };
        let strips = proptest::collection::vec((hold(), 0.0..1.0_f32, 10.0..80.0_f32), 1..4);
        let cases = (0..3_usize, 0.5..20.0_f32, any::<bool>(), hold(), strips);
        let mut runner = TestRunner::new(Config::with_cases(12));
        let run = runner.run(&cases, |(size, ease, on_form, on_top, strips)| {
            let (apart, alone, m) = &mut bodies.borrow_mut()[size];
            let form = if on_form { 1.0 } else { 0.0 };
            // The strips one over the other between the hips and the bust of the neutral body.
            let asset = apart.asset();
            let (waist, hips) = waist_and_hips(asset, &asset.neutral).expect("a waist");
            let (bust, _) = bust_and_waist(asset, &asset.neutral).expect("a bust");
            prop_assert!(hips < waist && waist < bust);
            #[allow(clippy::cast_precision_loss)]
            let step = (bust - hips) / strips.len() as f32;
            let strip = |(k, &(hold, share, height)): (usize, &(_, f32, f32))| {
                #[allow(clippy::cast_precision_loss)]
                let low = hips + k as f32 * step;
                let top = low + share * step;
                let above = (top + height).min(low + step);
                Under { hold, top, above }
            };
            let under: Vec<Under> = strips.iter().enumerate().map(strip).collect();
            let count = u32::try_from(under.len()).expect("a few");
            prop_assert!(apart.update_apart(m, form, ease, on_top, &under, false));
            prop_assert!(!apart.update_apart(m, form, ease, on_top, &under, false));
            prop_assert_eq!(apart.garments(), count + 1);

            // Each garment alone.
            let holds = under.iter().map(|under| under.hold).chain([on_top]);
            let (mut each, mut lowest_normals) = (Vec::new(), Vec::new());
            for (garment, hold) in (0..=count).zip(holds) {
                alone.update(m, form, ease, hold);
                each.push(alone.positions().to_vec());
                if garment == 0 {
                    lowest_normals.extend_from_slice(alone.normals());
                }
                if garment > 0 {
                    prop_assert_eq!(bits(apart.positions_of(garment)), bits(alone.positions()));
                    prop_assert_eq!(bits(apart.normals_of(garment)), bits(alone.normals()));
                    prop_assert_eq!(apart.surface_of(garment).pos, alone.positions());
                }
            }
            prop_assert_eq!(apart.positions_of(0), apart.positions());
            working_surface(apart, &under, &each, &lowest_normals)?;
            let highest = garment_of_a_point(apart, &under).map_err(TestCaseError::fail)?;

            // One garment again: the body it has alone, and nothing of the others.
            prop_assert!(apart.update_apart(m, form, ease, on_top, &[], false));
            prop_assert_eq!(apart.garments(), 1);
            prop_assert_eq!(bits(apart.positions()), bits(&each[count as usize]));
            prop_assert_eq!(apart.garment_at(highest), 0);
            prop_assert_eq!(apart.positions_of(1), apart.positions());
            // Without ease there is nothing to hold apart.
            apart.update_apart(m, form, 0.0, on_top, &under, false);
            prop_assert_eq!(apart.garments(), 1);
            prop_assert_eq!(apart.positions(), apart.base_positions());
            Ok(())
        });
        run.unwrap_or_else(|failed| panic!("{failed}"));
    }

    /// A body that takes the workspace of the ease field of another (D122) builds the same
    /// field and the same surface, to the bit, as one that builds its own: here the tree is
    /// of a size 54 at full form, the field of a size 38 on the skin.
    #[test]
    fn a_shared_ease_workspace_gives_the_same_field() {
        let (mut ui, m54) = body_at(54);
        let (mut alone, m38) = body_at(38);
        let (mut shared, _) = body_at(38);
        assert!(ui.update(&m54, 1.0, 20.0, None));
        shared.share_ease_workspace(&alone);
        let tree = |b: &super::BodyScene| format!("{:?}", b.ease_ws).contains("bvh: Some");
        assert!(!tree(&shared), "nothing to take before a field");
        shared.share_ease_workspace(&ui);
        assert!(tree(&shared), "the tree of the UI");
        assert!(alone.update(&m38, 0.0, 15.0, None));
        assert!(shared.update(&m38, 0.0, 15.0, None));
        assert_eq!(shared.ease_field, alone.ease_field);
        assert_eq!(shared.ease_field_stats, alone.ease_field_stats);
        assert_eq!(bits(shared.positions()), bits(alone.positions()));
    }

    /// The tree a service engine takes from the body of the UI, whatever its size and form, is
    /// the one it would build on the neutral shape; and a field whose workspace was made ready
    /// from the tree of the skin, in steps (shape, workspace, field, ease), is the field of one
    /// update, to the bit.
    #[test]
    fn a_body_in_steps_is_the_body_of_one_update() {
        let (mut ui, m54) = body_at(54);
        let (mut alone, m38) = body_at(38);
        assert!(ui.update(&m54, 1.0, 20.0, None));
        let built = super::BodyScene::neutral_bvh(ui.asset());
        assert_eq!(ui.neutral_tree(), built);

        let mut steps = super::BodyScene::with_neutral_bvh(ui.asset().clone(), ui.neutral_tree());
        for (m, form, ease) in [(&m38, 1.0, 15.0), (&m54, 0.0, 5.0)] {
            assert!(alone.update(m, form, ease, None));
            assert!(steps.update(m, form, 0.0, None));
            steps.prepare_ease_workspace();
            assert!(steps.refresh_ease_field() && !steps.refresh_ease_field());
            assert!(steps.update(m, form, ease, None));
            assert_eq!(steps.ease_field, alone.ease_field);
            assert_eq!(steps.ease_field_stats, alone.ease_field_stats);
            assert_eq!(bits(steps.positions()), bits(alone.positions()));
            assert_eq!(bits(steps.normals()), bits(alone.normals()));
            assert_eq!(steps.bvh(), alone.bvh());
            assert_eq!(
                steps.ease_gain_mm().map(f32::to_bits),
                alone.ease_gain_mm().map(f32::to_bits)
            );
        }
    }

    /// The ease is a node of its own (M3-T31a): its key is the surface under it and the ease.
    /// A new ease redoes it alone (not the form, not the field) and is a new body for whatever
    /// keys on the revision; a new size redoes the form and the field. The working surface
    /// stands off the form, in buffers of its own; the skin and the measured values do not
    /// move, to the bit.
    #[test]
    fn the_ease_is_a_node_with_its_own_key() {
        let (mut body, m42) = body_at(42);
        let m54 = body_at(54).1;
        assert!(body.update(&m42, 1.0, 0.0, None));
        assert!(!body.on_ease() && body.on_form());
        assert!(std::ptr::eq(
            body.positions(),
            body.form_positions.as_slice()
        ));
        assert_eq!(body.ease_field_for, None, "no field without ease");
        let form = body.form_revision;
        let revision = body.revision();
        let skin_revision = body.skin_revision();
        let skin = bits(body.skin_positions());
        let measured = crate::Measurement::ALL.map(|k| body.actual_mm(k).to_bits());
        assert!(body.update(&m42, 1.0, 10.0, None));
        assert!(body.on_ease() && body.on_form());
        assert_eq!(body.ease_mm(), 10.0);
        assert_ne!(body.revision(), revision, "a new body");
        assert_eq!(body.form_revision, form, "the form is not redone");
        assert_eq!(body.ease_field_for, Some(form), "the field of this form");
        assert!(!std::ptr::eq(
            body.positions(),
            body.form_positions.as_slice()
        ));
        assert!(
            bits(body.positions()) != bits(&body.form_positions),
            "eased"
        );
        assert_eq!(body.ease_stats().max_mm, 10.0);
        assert_eq!(body.ease_stats().folded_mm2, 0.0);
        // What the warning of the ease reads (review M3-d-1, m2): no fold left, while the
        // clefts hold some vertices on every body.
        let field = body.ease_field_stats();
        assert_eq!(field.folds_left, 0);
        assert!(field.held > 0 && field.searched > 0, "{field:?}");
        for (k, gain) in body.ease_gain_mm().into_iter().enumerate() {
            // 0.87–1.10 of 2π · ease (M3-T30).
            let share = gain / (std::f32::consts::TAU * 10.0);
            assert!((0.87..=1.10).contains(&share), "ring {k}: {gain} mm");
        }
        assert!(bits(body.skin_positions()) == skin, "the skin");
        assert_eq!(
            body.skin_revision(),
            skin_revision,
            "the skin is not redone"
        );
        let now = crate::Measurement::ALL.map(|k| body.actual_mm(k).to_bits());
        assert_eq!(now, measured, "the measured values");
        // The same inputs: nothing to do. Another ease: the ease only, the same field.
        assert!(!body.update(&m42, 1.0, 10.0, None));
        let revision = body.revision();
        assert!(body.update(&m42, 1.0, 15.0, None));
        assert_ne!(body.revision(), revision);
        assert_eq!(
            (body.form_revision, body.ease_field_for),
            (form, Some(form))
        );
        // Another size, or another form: the form again, then the field of the new form.
        assert_eq!(body.skin_revision(), skin_revision);
        assert!(body.update(&m54, 1.0, 15.0, None));
        assert_ne!(body.skin_revision(), skin_revision, "a new skin");
        let skin_revision = body.skin_revision();
        assert_ne!(body.form_revision, form);
        assert_eq!(body.ease_field_for, Some(body.form_revision));
        let form = body.form_revision;
        assert!(body.update(&m54, 0.0, 15.0, None));
        assert_eq!(
            body.skin_revision(),
            skin_revision,
            "the form is not the skin"
        );
        assert!(body.on_ease() && !body.on_form());
        assert_eq!(body.ease_field_for, Some(body.form_revision));
        assert_ne!(body.form_revision, form);
        assert!(
            bits(body.positions()) != bits(body.skin_positions()),
            "eased skin"
        );
        // Clamped as the form: above 20 is 20, NaN and below 0 are none.
        assert!(body.update(&m54, 0.0, 99.0, None));
        assert_eq!(body.ease_mm(), crate::doc::EASE_MAX_MM);
        assert_eq!(body.ease_mm(), 20.0);
        for none in [f32::NAN, -3.0, -0.0] {
            body.update(&m54, 0.0, none, None);
            assert_eq!(body.ease_mm().to_bits(), 0, "{none}");
            assert!(!body.on_ease());
            assert!(std::ptr::eq(body.positions(), body.skin_positions()));
        }
    }

    /// M3-d R2: in a gesture a new shape is eased with the field of the one before, and the
    /// next plain update rebuilds it; the body is then the one of a scene that never held a
    /// field, to the bit. Without ease no field is built, in a gesture or not; the first one
    /// is built even in a gesture.
    #[test]
    fn in_a_gesture_the_field_of_the_shape_before_holds() {
        let (mut body, m42) = body_at(42);
        let (m44, m54) = (body_at(44).1, body_at(54).1);
        for m in [&m54, &m42] {
            assert!(body.update(m, 1.0, 0.0, None));
            assert!(body.update_in_gesture(m, 0.5, 0.0, None));
        }
        assert_eq!(body.ease_field_for, None, "no ease, no field");
        assert!(!body.ease_field_behind());
        assert!(body.update_in_gesture(&m42, 1.0, 10.0, None));
        assert_eq!(
            body.ease_field_for,
            Some(body.form_revision),
            "the first field"
        );
        let field = body.form_revision;
        assert!(body.update_in_gesture(&m44, 1.0, 10.0, None));
        assert!(body.ease_field_behind());
        assert_eq!(body.ease_field_for, Some(field), "held");
        let held = bits(body.positions());
        // A still frame of the gesture: nothing to do; then the plain update rebuilds.
        assert!(!body.update_in_gesture(&m44, 1.0, 10.0, None));
        let revision = body.revision();
        assert!(body.update(&m44, 1.0, 10.0, None));
        assert_ne!(body.revision(), revision);
        assert!(!body.ease_field_behind());
        assert!(!body.update(&m44, 1.0, 10.0, None));
        let (mut fresh, _) = body_at(44);
        assert!(fresh.update(&m44, 1.0, 10.0, None));
        assert!(bits(body.positions()) == bits(fresh.positions()), "settled");
        assert!(bits(body.normals()) == bits(fresh.normals()), "normals");
        assert_eq!(body.ease_gain_mm(), fresh.ease_gain_mm());
        assert!(held != bits(fresh.positions()), "another field");
        // Behind with no ease: nothing to rebuild until there is one.
        assert!(body.update_in_gesture(&m54, 1.0, 10.0, None));
        assert!(body.update(&m54, 1.0, 0.0, None));
        assert!(!body.ease_field_behind());
        assert_ne!(body.ease_field_for, Some(body.form_revision));
        assert!(!body.update(&m54, 1.0, 0.0, None));
    }

    /// With the ease the garment moves as at a new size: the working surface, the curves, the
    /// cut mesh, the outlines and the table change, and the pieces lie flat, without a flipped
    /// triangle, at the three sizes of the checks; the measured values do not change.
    #[test]
    fn with_ease_the_garments_follow_and_lie_flat() {
        for json in GOLDEN {
            for size in [38, 44, 54] {
                let none = garment(json, size, 1.0, true);
                let mut eased = garment(json, size, 1.0, true);
                eased.submit(Command::Edit {
                    edit: Edit::SetEase { mm: 10.0 },
                    gesture: None,
                });
                eased.settle();
                let body = &eased.scene().body;
                assert!(body.on_ease() && !body.ease_field_behind());
                let (a, b) = (derived(&none), derived(&eased));
                assert!(a.0 != b.0 && a.1 != b.1 && a.4 != b.4, "size {size}");
                for key in crate::Measurement::ALL {
                    let before = none.scene().body.actual_mm(key).to_bits();
                    assert_eq!(body.actual_mm(key).to_bits(), before, "{key:?}");
                }
                let view = eased.scene().pattern.view();
                assert_eq!(view.pieces.len(), none.scene().pattern.view().pieces.len());
                for piece in &view.pieces {
                    assert!(!piece.stale, "size {size}");
                    assert!(
                        !matches!(
                            piece.issue,
                            Some(
                                crate::FlattenIssueKind::Flipped
                                    | crate::FlattenIssueKind::Overlap
                                    | crate::FlattenIssueKind::Failed
                            )
                        ),
                        "size {size}: piece {} {:?}",
                        piece.id.0,
                        piece.issue
                    );
                }
            }
        }
    }
}
