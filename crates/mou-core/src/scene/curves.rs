//! The curves of the document on the body (D27): one surface path per curve, its polyline in
//! space and its length.
//!
//! Each [`DerivedCurve`] remembers what its exact path was computed from: the kind, the node
//! ids, their anchors and the revision of the body. [`CurveScene::update`] compares those with
//! the document and the body, exactly (bits of the anchors), and recomputes only what differs:
//!
//! - **Source changed** (a curve added, a node moved, the kind or the node list changed, an
//!   undo): the curve is evaluated at once, whatever the time it takes. This is the curve being
//!   dragged; it never waits for the cap.
//! - **Body changed** (a measurement, a size): every curve is drawn at once on its previous
//!   path, evaluated on the new positions. The path is topological (faces, edges and
//!   barycentric coordinates), so it stays on the body; only its exact shape is stale. The
//!   curve is marked [`DerivedCurve::stale`] and evaluated exactly within a cap of
//!   [`CURVES_BUDGET_MS`] per update, the rest at the next ones, in turn (the first curve the
//!   cap left goes first, so a slider dragged for a long time starves none). Each update
//!   walks the curves once: no stale curve is skipped and none is evaluated twice. At least
//!   one stale curve is evaluated per update, so with no new edits every curve is exact after
//!   at most as many updates as there are stale curves. Without a clock (tests, recipes)
//!   there is no cap: one update leaves none stale.
//!
//! The result of an evaluation depends only on the source data and the body
//! ([`CurveEvaluator::evaluate`]): after the cap has let every curve through, the scene is
//! bit for bit what a new scene computes from scratch.
//!
//! **Ends on the centre.** With the mirror on, the other half of a line is its reflection: a
//! smooth line that ends on the middle line of the body must arrive square to it, or the
//! piece opened along the fold has a corner there (review of M3 stage B, M3).
//! [`CurveScene::update`] is given the mirror while it is on and tells the evaluator which
//! ends of an open smooth line of three nodes or more are on the middle line
//! ([`MirrorScene::side_of`], the test of the snap to the centre) and which way is square
//! to it there on the current body ([`MirrorScene::square`]:
//! `mou_geodesic::SplineEnd::Mirror`). The ends are an input of the path like the anchors:
//! turning the mirror on or off evaluates again the lines that have such an end, and no
//! other. With the mirror off every path is what it was before the ends existed, bit for bit.
//!
//! Memory: one [`CurveEvaluator`] (about 1.8 MB of scratch for the body), and per curve the
//! buffers of its inputs, path and polyline, kept when the curve is removed and handed to the
//! next one added. Once the buffers have grown to the curves being edited, nothing allocates
//! (`tests/no_alloc.rs`).

use glam::Vec3A;
use mou_geodesic::{BodySurface, CurveError, CurveEvaluator, CurvePath, SplineEnd, SplineEnds};
use mou_mesh::{PathPoint, SurfacePoint, Topology};

use crate::lines::{Anchor, CurveId, CurveKind, Lines, NodeId};
use crate::scene::body::{BodyScene, Polyline};
use crate::scene::mirror::MirrorScene;

/// Cap on the exact evaluation of stale curves in one update, ms (D27).
pub const CURVES_BUDGET_MS: f64 = 4.0;

/// A monotonic clock in milliseconds.
pub type ClockMs = fn() -> f64;

/// What [`CurveScene::update`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CurvesStatus {
    /// Some curve was added, removed, evaluated or redrawn: lengths and polylines changed.
    pub changed: bool,
    /// Curves still stale after this update: their exact paths come in the next updates.
    pub pending: u32,
}

/// One curve of the document on the body. See the [module docs](self).
#[derive(Clone, Debug)]
pub struct DerivedCurve {
    id: CurveId,
    // The inputs of `path`.
    kind: CurveKind,
    nodes: Vec<NodeId>,
    anchors: Vec<Anchor>,
    /// Whether the first and the last node are ends on the centre with the mirror on (module
    /// docs, "Ends on the centre").
    ends: [bool; 2],
    /// Body revision `path` was evaluated on.
    path_revision: u32,
    path: CurvePath,
    /// `path` on the body of `points_revision`, one point per path point.
    points: Vec<Vec3A>,
    points_revision: u32,
    /// The garment whose surface `points` are on ([`BodyScene::garment_of`]).
    garment: u32,
    length_mm: f64,
    error: Option<CurveError>,
    /// The source data differ from the inputs: evaluate in this update, without the cap.
    edited: bool,
}

impl DerivedCurve {
    fn empty() -> Self {
        Self {
            id: CurveId(0),
            kind: CurveKind::Spline,
            nodes: Vec::new(),
            anchors: Vec::new(),
            ends: [false; 2],
            path_revision: 0,
            path: CurvePath::new(),
            points: Vec::new(),
            points_revision: 0,
            garment: 0,
            length_mm: 0.0,
            error: None,
            edited: true,
        }
    }

    pub fn id(&self) -> CurveId {
        self.id
    }

    /// The kind the path was evaluated with.
    pub fn kind(&self) -> CurveKind {
        self.kind
    }

    /// The path on the surface (D16): one per curve, the one the cut of M2 follows. While
    /// [`DerivedCurve::stale`], the path of the previous body.
    pub fn path(&self) -> &CurvePath {
        &self.path
    }

    /// The path on the current body: one point per path point, mm.
    pub fn polyline(&self) -> Polyline<'_> {
        Polyline {
            points: &self.points,
            closed: self.path.path.closed,
        }
    }

    /// The garment whose surface the line runs on ([`BodyScene::garment_of`]).
    pub fn garment(&self) -> u32 {
        self.garment
    }

    /// Length of the polyline on the current body, mm; 0 for a curve that could not be
    /// evaluated. Exact unless [`DerivedCurve::stale`].
    pub fn length_mm(&self) -> f64 {
        self.length_mm
    }

    /// `true` while the path is the one of a previous body, evaluated on the current
    /// positions: drawn where it belongs, but its shape and length are not the exact ones.
    pub fn stale(&self) -> bool {
        self.points_revision != self.path_revision
    }

    /// Why the curve could not be evaluated, if it could not: it is then empty.
    pub fn error(&self) -> Option<CurveError> {
        self.error
    }

    /// `true` if `kind`, `nodes`, their anchors in `lines` and `ends` are the inputs of the
    /// path.
    fn same_source(
        &self,
        kind: CurveKind,
        nodes: &[NodeId],
        lines: &Lines,
        ends: [bool; 2],
    ) -> bool {
        self.kind == kind
            && self.ends == ends
            && self.nodes == nodes
            && self
                .anchors
                .iter()
                .zip(nodes)
                .all(|(&at, &id)| lines.node(id).is_some_and(|now| same_bits(at, now)))
    }

    /// Takes `kind`, `nodes`, their anchors in `lines` and `ends` as the new inputs.
    fn set_source(
        &mut self,
        id: CurveId,
        kind: CurveKind,
        nodes: &[NodeId],
        lines: &Lines,
        ends: [bool; 2],
    ) {
        self.id = id;
        self.kind = kind;
        self.ends = ends;
        self.nodes.clear();
        self.nodes.extend_from_slice(nodes);
        self.anchors.clear();
        // A curve only references existing nodes (an invariant of `Lines`); a missing one
        // would give an anchor no body has, and the evaluation reports it.
        self.anchors.extend(nodes.iter().map(|&id| {
            lines.node(id).unwrap_or(Anchor {
                face: u32::MAX,
                u: 0.0,
                v: 0.0,
            })
        }));
        self.edited = true;
    }
}

/// Every curve of the document on the body. See the [module docs](self).
pub struct CurveScene {
    evaluator: CurveEvaluator,
    /// One per curve of the document as of the last update, by increasing id.
    curves: Vec<DerivedCurve>,
    /// Buffers of removed curves, for the next ones added.
    spare: Vec<DerivedCurve>,
    /// The nodes of the curve being evaluated, as surface points.
    points: Vec<SurfacePoint>,
    /// Where the next round of stale evaluations starts.
    cursor: usize,
    /// Exact evaluations since the scene was made.
    evaluations: u64,
}

impl CurveScene {
    /// No curves yet; allocates the evaluator for `topo`.
    pub fn new(topo: &Topology) -> Self {
        Self {
            evaluator: CurveEvaluator::new(topo),
            curves: Vec::new(),
            spare: Vec::new(),
            points: Vec::new(),
            cursor: 0,
            evaluations: 0,
        }
    }

    /// Brings the curves up to date with `lines` and `body`. See the [module docs](self) for
    /// what is evaluated when. `centre` is the mirror while it is on
    /// ([`Document::symmetry`](crate::Document::symmetry) and a body that has one), `None`
    /// while it is off: with it, a smooth line that ends on the middle line arrives square
    /// to it. `budget_ms` caps the exact evaluation of stale curves, measured with `clock`;
    /// without a clock every curve is evaluated.
    pub fn update(
        &mut self,
        lines: &Lines,
        body: &BodyScene,
        centre: Option<&MirrorScene>,
        budget_ms: f64,
        clock: Option<ClockMs>,
    ) -> CurvesStatus {
        let _span = tracing::debug_span!("curves_update").entered();
        let start = clock.map(|now| now());
        let revision = body.revision();
        let mut changed = self.sync(lines, body, centre);

        // Edited curves first, all of them: the user is moving them.
        for i in 0..self.curves.len() {
            if self.curves[i].edited {
                self.evaluate(i, body, centre);
                changed = true;
            }
        }

        // A new body: every other curve is drawn on its previous path at once, on the surface
        // of its garment.
        for curve in &mut self.curves {
            let garment = body.garment_of(&curve.nodes, &curve.anchors);
            if curve.garment != garment {
                // Another surface is another body.
                curve.path_revision = revision.wrapping_sub(1);
            }
            if curve.points_revision != revision || curve.garment != garment {
                curve.garment = garment;
                let surface = body.surface_of(garment);
                curve
                    .path
                    .path
                    .positions(surface.topo, surface.pos, &mut curve.points);
                curve.length_mm = if curve.error.is_some() {
                    0.0
                } else {
                    curve.path.path.length(surface.topo, surface.pos)
                };
                curve.points_revision = revision;
                changed = true;
            }
        }

        // Then the exact paths of the stale curves, in turn, within the cap: one walk of the
        // curves from the cursor, which moves only once the walk is over (moving it during
        // the walk skipped curves). An interrupted walk resumes at the first curve it left.
        let count = self.curves.len();
        let first = self.cursor;
        let mut evaluated = 0;
        let mut resume = None;
        for k in 0..count {
            let i = (first + k) % count;
            if !self.curves[i].stale() {
                continue;
            }
            let over = match (start, clock) {
                (Some(start), Some(now)) => now() - start >= budget_ms,
                _ => false,
            };
            if over && evaluated > 0 {
                resume = Some(i);
                break;
            }
            self.evaluate(i, body, centre);
            evaluated += 1;
            changed = true;
        }
        if let Some(i) = resume {
            self.cursor = i;
        }

        let pending = self.curves.iter().filter(|c| c.stale()).count();
        CurvesStatus {
            changed,
            pending: u32::try_from(pending).unwrap_or(u32::MAX),
        }
    }

    /// The curve `id`, as of the last update.
    pub fn get(&self, id: CurveId) -> Option<&DerivedCurve> {
        self.curves
            .binary_search_by_key(&id, |c| c.id)
            .ok()
            .map(|i| &self.curves[i])
    }

    /// Every curve as of the last update, by increasing id.
    pub fn curves(&self) -> &[DerivedCurve] {
        &self.curves
    }

    /// Curves still stale.
    pub fn pending(&self) -> usize {
        self.curves.iter().filter(|c| c.stale()).count()
    }

    /// Exact evaluations since the scene was made: what the tests count to check that only
    /// the curves that changed are evaluated.
    pub fn evaluations(&self) -> u64 {
        self.evaluations
    }

    /// Matches the curves to those of `lines`: removes the ones gone, adds the new ones and
    /// marks as edited those whose source differs. Returns `true` if a curve was removed.
    fn sync(&mut self, lines: &Lines, body: &BodyScene, centre: Option<&MirrorScene>) -> bool {
        let mut removed = false;
        let mut i = 0;
        for curve in lines.curves() {
            while self.curves.get(i).is_some_and(|c| c.id < curve.id) {
                self.spare.push(self.curves.remove(i));
                removed = true;
            }
            let ends = ends_on_centre(curve.kind, curve.nodes, lines, body, centre);
            if self.curves.get(i).is_some_and(|c| c.id == curve.id) {
                let slot = &mut self.curves[i];
                if !slot.same_source(curve.kind, curve.nodes, lines, ends) {
                    slot.set_source(curve.id, curve.kind, curve.nodes, lines, ends);
                }
            } else {
                let mut slot = self.spare.pop().unwrap_or_else(DerivedCurve::empty);
                slot.set_source(curve.id, curve.kind, curve.nodes, lines, ends);
                self.curves.insert(i, slot);
            }
            i += 1;
        }
        while self.curves.len() > i {
            if let Some(slot) = self.curves.pop() {
                self.spare.push(slot);
            }
            removed = true;
        }
        if self.cursor >= self.curves.len() {
            self.cursor = 0;
        }
        removed
    }

    /// Evaluates curve `i` exactly on `body`, from its inputs; `centre` is the mirror while
    /// it is on.
    fn evaluate(&mut self, i: usize, body: &BodyScene, centre: Option<&MirrorScene>) {
        self.evaluations += 1;
        let curve = &mut self.curves[i];
        curve.edited = false;
        let revision = body.revision();
        curve.path_revision = revision;
        curve.points_revision = revision;

        // A closed curve of the document repeats its first node; the evaluator does not.
        let closed = curve.nodes.len() >= 2 && curve.nodes.first() == curve.nodes.last();
        let anchors = open(&curve.nodes, &curve.anchors);
        self.points.clear();
        let mut invalid = None;
        for (k, &at) in anchors.iter().enumerate() {
            if let Some(p) = body.surface_point(at) {
                self.points.push(p);
            } else {
                invalid = Some(CurveError::InvalidNode {
                    node: u32::try_from(k).unwrap_or(u32::MAX),
                });
                break;
            }
        }
        // On the surface of its garment: the working surface, but for garments apart.
        curve.garment = body.garment_of(&curve.nodes, &curve.anchors);
        let surface = body.surface_of(curve.garment);
        let ends = SplineEnds {
            first: spline_end(curve.ends[0], self.points.first(), &surface, centre),
            last: spline_end(curve.ends[1], self.points.last(), &surface, centre),
        };
        let result = match invalid {
            Some(err) => Err(err),
            None => self.evaluator.evaluate_with_ends(
                &surface,
                &self.points,
                curve.kind.to_geodesic(),
                closed,
                ends,
                &mut curve.path,
            ),
        };
        match result {
            Ok(info) => {
                curve.error = None;
                curve.length_mm = info.length_mm;
                curve
                    .path
                    .path
                    .positions(surface.topo, surface.pos, &mut curve.points);
            }
            Err(err) => {
                tracing::debug!(id = curve.id.0, %err, "curve not evaluated");
                curve.error = Some(err);
                curve.length_mm = 0.0;
                curve.path.path.points.clear();
                curve.path.path.closed = false;
                curve.path.node_index.clear();
                curve.points.clear();
            }
        }
    }
}

/// The anchors of the nodes of a line, each once: a closed curve of the document repeats its
/// first node.
fn open<'a>(nodes: &[NodeId], anchors: &'a [Anchor]) -> &'a [Anchor] {
    let closed = nodes.len() >= 2 && nodes.first() == nodes.last();
    if closed {
        &anchors[..anchors.len() - 1]
    } else {
        anchors
    }
}

/// Whether the first and the last node of the line through `nodes` are ends on the middle
/// line of `centre` (module docs, "Ends on the centre"). Neither without a mirror and for
/// every line whose ends the evaluator does not shape (taut, closed, of two nodes): turning
/// the mirror on or off leaves those as they are, without evaluating them again.
fn ends_on_centre(
    kind: CurveKind,
    nodes: &[NodeId],
    lines: &Lines,
    body: &BodyScene,
    centre: Option<&MirrorScene>,
) -> [bool; 2] {
    let (Some(mirror), [first, .., last]) = (centre, nodes) else {
        return [false; 2];
    };
    if kind != CurveKind::Spline || nodes.len() < 3 || first == last || !mirror.available() {
        return [false; 2];
    }
    let topo = body.topology();
    [*first, *last].map(|id| {
        lines
            .node(id)
            .and_then(|at| body.surface_point(at))
            .is_some_and(|p| mirror.side_of(topo, p).is_none())
    })
}

/// What the spline does at an end at `p`: on the centre the line goes on as its mirror
/// image and leaves square to the middle line ([`MirrorScene::square`]); free where there
/// is no such direction.
fn spline_end(
    on_centre: bool,
    p: Option<&SurfacePoint>,
    surface: &BodySurface<'_>,
    centre: Option<&MirrorScene>,
) -> SplineEnd {
    match (on_centre, p, centre) {
        (true, Some(&p), Some(mirror)) => mirror
            .square(surface.topo, surface.pos, p)
            .map_or(SplineEnd::Free, |normal| SplineEnd::Mirror { normal }),
        _ => SplineEnd::Free,
    }
}

impl CurveKind {
    /// The same kind in `mou-geodesic`.
    pub const fn to_geodesic(self) -> mou_geodesic::CurveKind {
        match self {
            Self::Spline => mou_geodesic::CurveKind::Spline,
            Self::Geodesic => mou_geodesic::CurveKind::Geodesic,
        }
    }
}

/// The anchor of a point of the body (D20): its face and barycentric coordinates.
pub fn anchor(p: SurfacePoint) -> Anchor {
    Anchor {
        face: p.face.0,
        u: p.uv[0],
        v: p.uv[1],
    }
}

/// The anchor of a point of a surface path, on one of the faces it lies on; `None` if it
/// names something `topo` does not have.
pub fn path_point_anchor(topo: &Topology, p: &PathPoint) -> Option<Anchor> {
    p.to_surface_point(topo).map(anchor)
}

fn same_bits(a: Anchor, b: Anchor) -> bool {
    a.face == b.face && a.u.to_bits() == b.u.to_bits() && a.v.to_bits() == b.v.to_bits()
}
