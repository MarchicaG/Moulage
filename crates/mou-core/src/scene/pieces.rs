//! The pieces on the body (D30–D33): the body cut along the curves, the region of each piece
//! and its status, the problems of the curves that do not cut, and what the piece pass draws.
//!
//! Inputs, compared exactly (D39): the paths of the curves that can cut and their nodes (a
//! copy of their points and of the indices of their nodes is kept: the cut is told the nodes,
//! `overlay_with_nodes`, so a V of one line is two legs wherever its apex is), whether the middle line cuts (the mirror, D48), the pieces of the document (ids
//! and seeds), the body revision and the look (mode, selected piece, point under the pointer).
//! What runs when:
//!
//! - **Overlay and cut** (span `cut`): only with [`Engine::curves_pending`] at 0 (D31), only
//!   when a path differs from the copy or the body from that of the last cut (the cut
//!   measures on its body: the length of each arc, the turn of a line at its nodes; the
//!   middle line has the same path at every size), and only when someone needs the regions: there are
//!   pieces, or the pieces mode is on. Drawing lines on a body without pieces costs nothing
//!   more than before: the first change of a path after a cut only marks the cut out of date
//!   and clears the problems. While some curves are stale the previous cut stays: its regions
//!   are topological, so the pieces keep their regions and are redrawn on the new body, but
//!   [`PieceScene::mesh`] is `None`. The overlay finds the curves that cannot cut
//!   ([`CurveProblem`]): they are those of the current paths whenever the regions are
//!   needed, and there are none otherwise. A cut that fails with [`CutError::Unsplittable`]
//!   leaves that curve out and cuts again, at most [`MAX_CUT_ROUNDS`] times; any other
//!   failure leaves no regions and every piece [`PieceStatus::Waiting`]. Nothing panics.
//! - **Regions** (once per cut): whether each is a disc, from the Euler characteristic of the
//!   region with its vertices split into sectors at the cut edges (D34): `χ = V − E + F = 1`;
//!   and which centres it borders ([`PieceScene::centres`]).
//! - **The middle line** (D48): with the mirror on, the two centres of
//!   [`MirrorScene`](crate::scene::MirrorScene) cut after every curve, with the reserved ids
//!   [`CurveId::CENTRE_FRONT`] and [`CurveId::CENTRE_BACK`], larger than every id of a line.
//!   Where a line of the user runs along the centre, the stretch is an arc of the line (the
//!   smaller key, M2-A coda) and the centre is one of its sharers: the zone closes the same,
//!   and [`PieceScene::centres`] counts the sharers too. A centre is never a problem of the
//!   lines: a defect of one is left out of [`PieceScene::warnings`].
//! - **Positions** (at every new body while the regions are needed, before the cut of that
//!   body while curves are stale): the vertices of the cut mesh,
//!   their normals interpolated from those of the body, the area of every region and how much
//!   of it is head, hands or feet (D33): more than [`NOT_WEARABLE_TOLERANCE_MM2`], or more
//!   than [`NOT_WEARABLE_TOLERANCE_FRACTION`] of the region, and it cannot be worn.
//! - **Statuses** (span `pieces`): the region of each seed; the piece with the smallest id in a
//!   region owns it, the others are [`PieceStatus::Twin`]; then the region decides
//!   [`PieceStatus::NotWearable`], [`PieceStatus::NotDisk`] or [`PieceStatus::Ok`].
//! - **Hems** (with the statuses or the positions, D98): the lines along which a piece on the
//!   table ends with nothing of another piece below it ([`PieceScene::hems`]), the ones the
//!   pattern lengthens by their drop.
//! - **Draw** ([`PieceDraw`]): the faces of every `Ok` piece in its colour and the free region
//!   under the pointer, rebuilt only when what it shows changed; at a new body only positions
//!   and normals are rewritten.
//!
//! Memory: every buffer is kept from one update to the next. A frame without changes, and a
//! frame with a new body, allocate nothing once the buffers have grown; a frame that cuts
//! allocates only inside `spade` (see `docs/DECISIONS.md`, M2-T05 and M2-T10).
//!
//! [`Engine::curves_pending`]: crate::Engine::curves_pending

use glam::Vec3A;
use mou_mesh::body::zones::FaceZone;
use mou_mesh::cut::{
    CurveDefect, CutCurve, CutError, CutMesh, CutStats, CutWorkspace, Overlay, cut,
    overlay_with_nodes,
};
use mou_mesh::{FaceId, PathPoint, SurfacePath, SurfacePoint, VertexId};

use mou_pattern::hem::{facing, is_hem};

use crate::command::Mode;
use crate::lines::{Anchor, CurveId};
use crate::pieces::{PieceId, Pieces};
use crate::scene::body::BodyScene;
use crate::scene::curves::{CurveScene, DerivedCurve};
use crate::scene::halves::Before;
use crate::theme;
use crate::update::{CurveProblem, PieceStatus};

/// Most cuts in one update: after the first, each round leaves out one more curve the
/// triangulation refused ([`CutError::Unsplittable`]).
pub const MAX_CUT_ROUNDS: usize = 8;

/// Area of head, hands and feet a region may hold and still be worn, mm² (precises D33). A
/// line drawn by hand on the neck base, the wrist or the ankle strays a few millimetres into
/// the zone beyond it: a neckline 10 mm above the neck base all around leaves about
/// 1 800 mm² of head under it, 15 mm about 3 500 (a high collar: not wearable). A whole hand
/// is about 30 000 mm², the head and the feet more. See also
/// [`NOT_WEARABLE_TOLERANCE_FRACTION`].
pub const NOT_WEARABLE_TOLERANCE_MM2: f64 = 2500.0;

/// Fraction of its area a region may have on head, hands and feet and still be worn
/// (precises D33): a small region drawn on the face, an ear or a finger is mostly there, and
/// cannot be worn however small it is. A bodice whose neckline strays 10 mm above the neck
/// base has about 1 % of it there; the end of a sleeve cut off at the elbow, whose wrist strays
/// 40 mm onto the hand on one side, about 8 %, and it is worn like the sleeve it was part of.
pub const NOT_WEARABLE_TOLERANCE_FRACTION: f64 = 0.25;

/// `true` if a region of `area_mm2` with `blocked_mm2` of it on head, hands and feet can be
/// worn: neither over [`NOT_WEARABLE_TOLERANCE_MM2`] nor over
/// [`NOT_WEARABLE_TOLERANCE_FRACTION`] of the region. A region all, or almost all, inside
/// those zones is never wearable.
#[must_use]
pub fn wearable(area_mm2: f64, blocked_mm2: f64) -> bool {
    blocked_mm2 <= NOT_WEARABLE_TOLERANCE_MM2
        && blocked_mm2 <= NOT_WEARABLE_TOLERANCE_FRACTION * area_mm2
}

/// How much an arc faces down from its piece, measured as `mou_pattern::hem` measures an edge
/// on the table ([`facing`]: the cosine of the angle between the outward normal of its chord
/// and the grain towards the feet; a hem if [`is_hem`]), on the body: `out` is the step
/// across the arc from the piece to the other side, summed along it, `chord` goes from its
/// first point to its last, `up` is the grain of the piece upwards ([`Region::up`]; the up of
/// the body for a piece level all over). The normal is `out` without its part along the
/// chord: an armhole, upright, is no hem. An arc that closes on itself (a cuff that the seam
/// of the sleeve opens on the table) has no chord on the body: `out` is taken whole.
fn hem_facing(out: Vec3A, chord: Vec3A, up: Vec3A) -> f64 {
    let normal = match chord.try_normalize() {
        Some(along) => out - along * out.dot(along),
        None => out,
    };
    let down = -up.try_normalize().unwrap_or(Vec3A::Y);
    facing(normal.as_dvec3(), down.as_dvec3())
}

const NONE: u32 = u32::MAX;

/// What the pieces look like, besides the document: the view state of the engine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PieceLook {
    pub mode: Mode,
    /// The selected piece, drawn more opaque in the pieces mode.
    pub selected: Option<PieceId>,
    /// The point of the body under the hovering pointer, in the pieces mode.
    pub hover: Option<SurfacePoint>,
}

/// The inputs of [`PieceScene::update`].
pub struct PieceInput<'a> {
    pub body: &'a BodyScene,
    pub curves: &'a CurveScene,
    pub pieces: &'a Pieces,
    /// Curves still stale (D27): no cut while there are some (D31).
    pub pending: u32,
    pub look: PieceLook,
    /// The centre front and the centre back, while the mirror is on: they cut after the
    /// curves (D48).
    pub centre: Option<&'a [SurfacePath; 2]>,
}

/// [`PieceScene::centres`]: the piece borders the centre front.
pub const CENTRE_FRONT_BIT: u8 = 1;
/// [`PieceScene::centres`]: the piece borders the centre back.
pub const CENTRE_BACK_BIT: u8 = 2;

/// The bit of [`PieceScene::centres`] of the curve of key `key`; 0 for a line of the user.
fn centre_bit(key: u32) -> u8 {
    match CurveId(key) {
        CurveId::CENTRE_FRONT => CENTRE_FRONT_BIT,
        CurveId::CENTRE_BACK => CENTRE_BACK_BIT,
        _ => 0,
    }
}

/// What changed since the last [`PieceScene::take_changes`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PiecesChanges(u8);

impl PiecesChanges {
    /// Nothing changed.
    pub const NONE: Self = Self(0);
    /// The problems of the curves ([`PieceScene::problem`]).
    pub const PROBLEMS: Self = Self(1);
    /// The status or the area of a piece ([`PieceScene::status`]).
    pub const STATUSES: Self = Self(1 << 1);
    /// What the lines show of the pieces: the hems on the body ([`PieceScene::hems`]) or the
    /// cuts into pieces on the table ([`PieceScene::inner_cuts`]).
    pub const MARKS: Self = Self(1 << 2);

    /// Whether every change of `other` is in `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Adds the changes of `other`.
    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    /// Adds the changes of `other` when `on`.
    pub fn insert_if(&mut self, other: Self, on: bool) {
        if on {
            self.insert(other);
        }
    }
}

/// A hem on the body (D98, review M4-c M1): piece `piece`, on the table, ends along line
/// `curve` with nothing of another piece on the table across it, and is above it. The pattern
/// lengthens such an edge by the drop of the line (a free edge facing down,
/// `mou_pattern::hem::hem_edges`); the body shows its fringe, the lines bar its drop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct HemLine {
    pub curve: CurveId,
    pub piece: PieceId,
}

/// A line that goes on into a piece on the table past the last line it meets and ends there,
/// for [`TAIL_MIN_MM`] or more (D31, review M2-a m5): the piece is cut along it, and on the
/// pattern the two lips of the cut are a dart that ends at the free end (D34). Shorter, the
/// stretch is a tail drawn past a crossing and cuts nothing.
///
/// [`TAIL_MIN_MM`]: mou_mesh::cut::TAIL_MIN_MM
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InnerCut {
    pub curve: CurveId,
    pub piece: PieceId,
    /// The free end, inside the piece: a point of the body.
    pub at: PathPoint,
    /// Length of the cut from the line it leaves to the free end, on the body of the cut, mm.
    pub length_mm: f64,
}

/// A curve that does not cut (D31), as the draw list marks it on the body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurveWarning {
    pub id: CurveId,
    pub problem: CurveProblem,
    /// Where on the curve the problem is, when the overlay tells: a point of the path the
    /// curve had at the cut (`CurveDefect::point`).
    pub at: Option<PathPoint>,
}

/// What a point of the body is for the piece tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PieceTarget {
    /// No regions to tell: no cut yet, or the cut failed.
    Unknown,
    /// A region without a piece, that can become one.
    Free,
    /// A region without a piece that holds the head, a hand or a foot: it cannot become one.
    NotWearable,
    /// The region of this piece (the one with the smallest id whose seed is there).
    Piece(PieceId),
}

/// The triangles of the piece pass: one vertex stream for every piece, in the layout of
/// `mou_render::PieceBuffers` (positions and normals 16 bytes apart, linear colours with
/// straight alpha).
#[derive(Clone, Debug, Default)]
pub struct PieceDraw {
    pub positions: Vec<Vec3A>,
    pub normals: Vec<Vec3A>,
    pub colors: Vec<[u8; 4]>,
    pub indices: Vec<u32>,
    /// The vertex of the cut mesh of each vertex.
    source: Vec<u32>,
    /// Per `Ok` piece drawn, its vertices, by increasing id.
    ranges: Vec<(PieceId, std::ops::Range<u32>)>,
    revision: u32,
    layout_revision: u32,
}

impl PieceDraw {
    /// Grows by one (wrapping) whenever anything changes.
    pub fn revision(&self) -> u32 {
        self.revision
    }

    /// Grows by one (wrapping) whenever the triangles or the colours change; only positions
    /// and normals changed if [`PieceDraw::revision`] moved alone.
    pub fn layout_revision(&self) -> u32 {
        self.layout_revision
    }
}

/// Whether the cut mesh is the cut of the current paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MeshState {
    /// Not cut yet, or cut for other paths.
    Outdated,
    Ok,
    /// The last cut failed: no regions.
    Failed,
}

/// A piece that stops this near to a girth of the body still has it ([`PieceScene::reaches`]), mm:
/// a waist drawn a little under that of the body, a rim just under the bust line.
pub const REACH_MM: f32 = 30.0;

/// A region of the cut mesh.
#[derive(Clone, Copy, Debug, Default)]
struct Region {
    /// Some face of the region is of the head, a hand or a foot.
    blocked: bool,
    /// Not too much of head, hands and feet on the current body: [`wearable`].
    wearable: bool,
    disk: bool,
    area_mm2: f64,
    /// Area of the faces of the head, the hands and the feet.
    blocked_mm2: f64,
    /// The piece with the smallest id whose seed is here.
    owner: Option<PieceId>,
    /// The centres the region borders: [`CENTRE_FRONT_BIT`], [`CENTRE_BACK_BIT`].
    centres: u8,
    /// The lowest and the highest point of its faces that are not of an arm, a hand or the head,
    /// mm; [`Region::NO_HEIGHTS`] without any.
    heights: [f32; 2],
    /// The up of the body along the surface, summed over the region weighted by area: the
    /// grain of the piece as its flattening sets it (`mou_pattern::flatten::job`, D35).
    up: Vec3A,
}

impl Region {
    /// [`Region::heights`] of no face.
    const NO_HEIGHTS: [f32; 2] = [f32::INFINITY, f32::NEG_INFINITY];

    /// The status and the area of the one piece in it.
    const fn state(&self) -> (PieceStatus, f64) {
        if !self.wearable {
            (PieceStatus::NotWearable, 0.0)
        } else if !self.disk {
            (PieceStatus::NotDisk, 0.0)
        } else {
            (PieceStatus::Ok, self.area_mm2)
        }
    }
}

/// Counts of one region for its Euler characteristic.
#[derive(Clone, Copy, Debug, Default)]
struct RegionCount {
    faces: u32,
    /// Half-edges whose edge is inside the region: both faces in it, not a cut.
    inner_halfedges: u32,
    /// Vertices whose whole fan is in the region without a cut through it: one sector.
    inner_vertices: u32,
    zone: FaceZone,
}

/// One piece as resolved on the cut.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PieceState {
    id: PieceId,
    seed: Anchor,
    region: u32,
    status: PieceStatus,
    area_mm2: f64,
}

/// What the draw shows, besides positions.
#[derive(Clone, Copy, Debug, PartialEq)]
struct DrawKey {
    layout: u64,
    mode: Mode,
    selected: Option<PieceId>,
    hovered: Option<PieceId>,
    hover_region: u32,
}

/// The cut of the body and the pieces on it. See the [module docs](self).
pub struct PieceScene {
    ws: CutWorkspace,
    overlay: Overlay,
    mesh: CutMesh,
    /// Whether `overlay` and `mesh` are the cut of the paths in `input_*`.
    mesh_state: MeshState,
    /// Cuts of the mesh since the scene was made.
    cuts: u64,
    /// Grows whenever the cut, the positions of the cut mesh or the statuses may have
    /// changed: [`PieceScene::revision`].
    revision: u64,

    // The paths the overlay was computed from: per curve its key, where its points end and
    // whether it is closed.
    input_keys: Vec<u32>,
    input_ends: Vec<u32>,
    input_closed: Vec<bool>,
    input_points: Vec<PathPoint>,
    /// The nodes of each path (`CurvePath::node_index`): where those of each curve end.
    input_nodes: Vec<u32>,
    input_node_ends: Vec<u32>,
    /// Whether the middle line cut with them.
    input_centre: bool,
    /// Body revision the last cut was made on: the cut measures on its body
    /// (`CutArc::length_mm`, the turn of a line at its nodes), so a new body cuts again even
    /// where the paths stay (the middle line does at every size).
    cut_body: Option<u32>,
    /// The last cut has not failed, and whether the middle line cut in it.
    whole: Option<bool>,
    /// The curves changed since the paths were last compared.
    paths_changed: bool,

    /// The curves of a cut, borrowed for its duration; kept for its capacity.
    curve_buf: Vec<CutCurve<'static>>,
    /// Their nodes, the same way.
    node_buf: Vec<&'static [u32]>,
    /// Curves left out by the last cut because the triangulation refused them.
    excluded: Vec<u32>,
    /// Whether the last update had every curve exact.
    ready: bool,
    /// Body revision of the last update.
    body_revision: Option<u32>,
    /// The problems of the curves, by increasing id.
    problems: Vec<CurveWarning>,
    problems_next: Vec<CurveWarning>,
    /// Grows (wrapping) whenever `problems` changes.
    problems_revision: u32,

    regions: Vec<Region>,
    counts: Vec<RegionCount>,
    /// Per vertex of the cut mesh: 0 not seen, 1 inside its region, 2 on a cut or a border.
    vertex_flags: Vec<u8>,

    /// The cut mesh on the current body, and its normals.
    pos: Vec<Vec3A>,
    nrm: Vec<Vec3A>,
    /// Body revision of `pos`.
    pos_revision: Option<u32>,

    states: Vec<PieceState>,
    /// The buffer of the next.
    states_next: Vec<PieceState>,
    /// What the statuses were resolved for: cut, body and whether the mesh could be used.
    states_for: Option<(u64, Option<u32>, bool)>,
    /// Grows when a piece changes region or status, or the regions change.
    layout: u64,

    /// [`PieceScene::hems`], and the next ones while they are found.
    hems: Vec<HemLine>,
    hems_next: Vec<HemLine>,
    /// [`PieceScene::inner_cuts`], and the next ones while they are found.
    inner_cuts: Vec<InnerCut>,
    inner_cuts_next: Vec<InnerCut>,

    draw: PieceDraw,
    draw_key: Option<DrawKey>,
    /// Per vertex of the cut mesh, its index in the draw while a region is written.
    remap: Vec<u32>,

    changes: PiecesChanges,

    /// The cut before the step of the user, for what a line cuts off a piece.
    pub(super) before: Before,
}

impl Default for PieceScene {
    fn default() -> Self {
        Self::new()
    }
}

impl PieceScene {
    /// No cut yet: the first update computes it.
    pub fn new() -> Self {
        Self {
            ws: CutWorkspace::new(),
            overlay: Overlay::new(),
            mesh: CutMesh::new(),
            mesh_state: MeshState::Outdated,
            cuts: 0,
            revision: 0,
            input_keys: Vec::new(),
            input_ends: Vec::new(),
            input_closed: Vec::new(),
            input_points: Vec::new(),
            input_nodes: Vec::new(),
            input_node_ends: Vec::new(),
            input_centre: false,
            cut_body: None,
            whole: None,
            paths_changed: true,
            ready: false,
            body_revision: None,
            curve_buf: Vec::new(),
            node_buf: Vec::new(),
            excluded: Vec::new(),
            problems: Vec::new(),
            problems_next: Vec::new(),
            problems_revision: 0,
            regions: Vec::new(),
            counts: Vec::new(),
            vertex_flags: Vec::new(),
            pos: Vec::new(),
            nrm: Vec::new(),
            pos_revision: None,
            states: Vec::new(),
            states_next: Vec::new(),
            states_for: None,
            layout: 0,
            hems: Vec::new(),
            hems_next: Vec::new(),
            inner_cuts: Vec::new(),
            inner_cuts_next: Vec::new(),
            draw: PieceDraw::default(),
            draw_key: None,
            remap: Vec::new(),
            changes: PiecesChanges::default(),
            before: Before::default(),
        }
    }

    /// Tells the scene that some path may have changed: the next update with every curve
    /// ready compares them with those of the last cut.
    pub fn mark_paths_changed(&mut self) {
        self.paths_changed = true;
    }

    /// Brings the cut, the statuses and the draw up to date. See the [module docs](self).
    pub fn update(&mut self, input: &PieceInput<'_>) {
        let ready = input.pending == 0;
        self.ready = ready;
        let need_mesh = !input.pieces.is_empty() || input.look.mode == Mode::Pieces;
        let centre = input.centre.is_some();
        if centre != self.input_centre {
            self.paths_changed = true;
        }
        if ready && self.paths_changed {
            if need_mesh {
                self.paths_changed = false;
                if !self.same_paths(input.curves, centre) {
                    self.copy_paths(input.curves, centre);
                    self.mesh_state = MeshState::Outdated;
                }
            } else if self.mesh_state != MeshState::Outdated {
                if self.same_paths(input.curves, centre) {
                    self.paths_changed = false;
                } else {
                    // Nobody needs the regions: no cut, but neither the mesh nor the problems
                    // are those of the lines any more. The paths are compared again, and
                    // copied, when the regions are needed; until then nothing is compared.
                    self.mesh_state = MeshState::Outdated;
                    self.clear_problems();
                }
            }
        }
        // What the last cut measured on its body is that of another body: cut again, as a new
        // engine does on this one.
        if ready && need_mesh && self.cut_body != Some(input.body.revision()) {
            self.mesh_state = MeshState::Outdated;
        }
        let cut_now = ready && need_mesh && self.mesh_state == MeshState::Outdated;
        if cut_now {
            self.cut(input.body, input.curves, input.centre);
        }

        let usable = self.mesh_state == MeshState::Ok;
        let body_revision = input.body.revision();
        self.body_revision = Some(body_revision);
        // Positions only for someone who looks at them: at a new body the cut mesh of a
        // garment without pieces, seen in the lines or the body mode, waits.
        let moved = usable && need_mesh && (cut_now || self.pos_revision != Some(body_revision));
        let pos_revision = if moved {
            Some(body_revision)
        } else {
            self.pos_revision
        };
        let states_for = Some((self.cuts, pos_revision, usable));
        let resolve = self.states_for != states_for || !self.same_pieces(input.pieces);
        // The span only when there is work: an idle frame has none of its own.
        let work = moved || resolve || self.draw_key != Some(self.draw_key(&input.look, usable));
        let _span = work.then(|| tracing::debug_span!("pieces").entered());
        if cut_now && usable {
            self.region_topology(input.body);
            self.layout += 1;
        }
        if moved {
            self.positions(input.body);
        }
        if resolve {
            self.states_for = states_for;
            self.resolve(input.body, input.pieces, usable);
        }
        if cut_now || moved || resolve {
            self.revision += 1;
            self.refresh_hems(usable);
            self.refresh_inner_cuts(usable);
        }
        self.refresh_draw(&input.look, usable, moved);
    }

    /// What changed since the last call, for the views of the UI.
    pub fn take_changes(&mut self) -> PiecesChanges {
        std::mem::take(&mut self.changes)
    }

    /// Why curve `id` does not cut, if it does not (D31): as of the last cut, which is the one
    /// of the current paths whenever the regions are needed (pieces, or the pieces mode).
    /// When they are not, a change of the paths clears the problems instead of cutting.
    pub fn problem(&self, id: CurveId) -> Option<CurveProblem> {
        self.problems
            .binary_search_by_key(&id, |w| w.id)
            .ok()
            .map(|i| self.problems[i].problem)
    }

    /// Every curve with a problem ([`PieceScene::problem`]), by increasing id.
    pub fn warnings(&self) -> &[CurveWarning] {
        &self.problems
    }

    /// Grows by one (wrapping) whenever [`PieceScene::warnings`] changes.
    pub fn warnings_revision(&self) -> u32 {
        self.problems_revision
    }

    /// The hems on the body as of the last update, by curve then piece ([`HemLine`]): those of
    /// [`PieceScene::last_cut`], so they stay while some curves are stale. Empty without a
    /// piece on the table.
    pub fn hems(&self) -> &[HemLine] {
        &self.hems
    }

    /// Whether line `curve` runs between two pieces on the table, or cuts into one, on the
    /// current cut: where the pattern may have a seam along it.
    pub fn sewn(&self, curve: CurveId) -> bool {
        self.along(curve, |sides| sides == [true; 2])
    }

    /// Whether line `curve` runs along a piece on the table, on the current cut: where the
    /// pattern may have an edge along it.
    pub fn borders(&self, curve: CurveId) -> bool {
        self.along(curve, |sides| sides != [false; 2])
    }

    /// Whether a stretch of line `curve` has on its two sides what `want` asks for: for each,
    /// whether a piece on the table is there.
    fn along(&self, curve: CurveId, want: impl Fn([bool; 2]) -> bool) -> bool {
        let Some(mesh) = self.mesh() else {
            return false;
        };
        let on_table = |region: u32| {
            self.region_owner(region)
                .is_some_and(|id| self.status(id).0 == PieceStatus::Ok)
        };
        (0..).zip(&mesh.arcs).any(|(a, arc)| {
            let along =
                arc.curve == curve.0 || mesh.arc_sharers(a).iter().any(|s| s.curve == curve.0);
            along && !arc.ignored && want(arc.sides.map(on_table))
        })
    }

    /// Whether line `curve` is a hem of some piece ([`PieceScene::hems`]).
    pub fn is_hem(&self, curve: CurveId) -> bool {
        self.hems_of(curve).next().is_some()
    }

    /// The pieces line `curve` is a hem of ([`PieceScene::hems`]).
    pub fn hems_of(&self, curve: CurveId) -> impl Iterator<Item = PieceId> + '_ {
        let start = self.hems.partition_point(|h| h.curve < curve);
        self.hems[start..]
            .iter()
            .take_while(move |h| h.curve == curve)
            .map(|h| h.piece)
    }

    /// The cuts into pieces on the table as of the last update, by curve, then piece, then
    /// along the cut ([`InnerCut`]): those of [`PieceScene::last_cut`], so they stay while
    /// some curves are stale. Empty without a piece on the table.
    pub fn inner_cuts(&self) -> &[InnerCut] {
        &self.inner_cuts
    }

    /// The longest cut line `curve` makes into a piece on the table, mm
    /// ([`PieceScene::inner_cuts`]); `None` if it makes none.
    pub fn inner_cut_mm(&self, curve: CurveId) -> Option<f64> {
        let start = self.inner_cuts.partition_point(|c| c.curve < curve);
        self.inner_cuts[start..]
            .iter()
            .take_while(|c| c.curve == curve)
            .map(|c| c.length_mm)
            .reduce(f64::max)
    }

    /// The status and the area on the body (mm², 0 unless `Ok`) of piece `id`, as of the last
    /// update; a piece the scene has not seen yet is waiting.
    pub fn status(&self, id: PieceId) -> (PieceStatus, f64) {
        self.states.binary_search_by_key(&id, |s| s.id).ok().map_or(
            (PieceStatus::Waiting, 0.0),
            |i| {
                let s = &self.states[i];
                (s.status, s.area_mm2)
            },
        )
    }

    /// Whether some piece reaches each of `levels` (heights on the body, mm) on the trunk or the
    /// legs, within [`REACH_MM`], as of the last update. A hem is lower by the `drop` of its line, mm
    /// (a skirt drawn to above the hips and let down past them). All `true` while no piece is `Ok`. Level by
    /// level: a top and a skirt apart do not reach what is between them.
    pub fn reaches<const N: usize>(
        &self,
        levels: [f32; N],
        drop: impl Fn(CurveId) -> f64,
    ) -> [bool; N] {
        let mut worn = self
            .states
            .iter()
            .filter(|s| s.status == PieceStatus::Ok)
            .filter_map(|s| {
                let [low, high] = self.regions.get(s.region as usize)?.heights;
                let hems = self.hems.iter().filter(|h| h.piece == s.id);
                let drop = hems.map(|h| drop(h.curve)).fold(0.0, f64::max);
                #[expect(clippy::cast_possible_truncation, reason = "millimetres")]
                let drop = drop as f32;
                Some([low - drop, high])
            })
            .peekable();
        if worn.peek().is_none() {
            return [true; N];
        }
        let mut out = [false; N];
        for [low, high] in worn {
            for (reached, y) in out.iter_mut().zip(levels) {
                *reached |= low - REACH_MM <= y && y <= high + REACH_MM;
            }
        }
        out
    }

    /// The centres the region of piece `id` borders, as of the last update:
    /// [`CENTRE_FRONT_BIT`], [`CENTRE_BACK_BIT`], both or none (no mirror, a piece that waits).
    /// An arc of a line of the user that runs along the centre counts (the centre shares it).
    pub fn centres(&self, id: PieceId) -> u8 {
        self.region(id)
            .and_then(|r| self.regions.get(r as usize))
            .map_or(0, |r| r.centres)
    }

    /// What the point `p` of the body is for the piece tool, as of the last update.
    /// While curves are stale these are the regions of the last cut, as the statuses are.
    pub fn target(&self, p: SurfacePoint) -> PieceTarget {
        let usable = self.mesh_state == MeshState::Ok;
        let Some(region) = usable.then(|| self.mesh.region_at(p)).flatten() else {
            return PieceTarget::Unknown;
        };
        match self.regions.get(region as usize) {
            None => PieceTarget::Unknown,
            Some(r) => match r.owner {
                Some(id) => PieceTarget::Piece(id),
                None if r.wearable => PieceTarget::Free,
                None => PieceTarget::NotWearable,
            },
        }
    }

    /// The body cut along the current paths of the curves, as of the last update: `None`
    /// before the first cut, after a cut that failed, while some curve is stale, while
    /// nobody needs the regions and the lines changed, and from a change of the curves to
    /// the next update. Never the cut of other paths.
    pub fn mesh(&self) -> Option<&CutMesh> {
        (self.mesh_state == MeshState::Ok && self.ready && !self.paths_changed)
            .then_some(&self.mesh)
    }

    /// The cut the regions and the statuses are of, as of the last update: the cut of the
    /// current paths ([`PieceScene::mesh`]) or, while some curves are stale, the previous one,
    /// whose regions the pieces keep on the new body (D31). `None` before the first cut and
    /// after a cut that failed.
    pub fn last_cut(&self) -> Option<&CutMesh> {
        (self.mesh_state == MeshState::Ok).then_some(&self.mesh)
    }

    /// The region of [`PieceScene::last_cut`] that holds the seed of piece `id`, as of the
    /// last update; `None` for a piece that waits or that the scene has not seen.
    pub fn region(&self, id: PieceId) -> Option<u32> {
        let i = self.states.binary_search_by_key(&id, |s| s.id).ok()?;
        let region = self.states[i].region;
        (region != NONE).then_some(region)
    }

    /// The piece that owns `region` of [`PieceScene::last_cut`] (the one with the smallest
    /// id whose seed is there), as of the last update.
    pub fn region_owner(&self, region: u32) -> Option<PieceId> {
        self.regions.get(region as usize).and_then(|r| r.owner)
    }

    /// Grows whenever the cut, the positions of the cut mesh or the statuses of the pieces may
    /// have changed: equal revisions, same [`PieceScene::last_cut`], regions and statuses.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The area of every region of [`PieceScene::mesh`] on the body of the last update, mm²,
    /// by region; empty without a mesh, or when nobody needed the regions on that body.
    pub fn region_areas(&self) -> impl ExactSizeIterator<Item = f64> + '_ {
        let regions = if self.mesh().is_some() && self.pos_revision == self.body_revision {
            &self.regions[..]
        } else {
            &[]
        };
        regions.iter().map(|r| r.area_mm2)
    }

    /// The regions of [`PieceScene::mesh`] a tap would make an `Ok` piece of, or that one
    /// already is: discs that can be worn, on the body of the last update. 0 when
    /// [`PieceScene::region_areas`] is empty.
    pub fn closed_regions(&self) -> u32 {
        let current = self.mesh().is_some() && self.pos_revision == self.body_revision;
        let n = if current {
            self.regions.iter().filter(|r| r.disk && r.wearable).count()
        } else {
            0
        };
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    /// The overlay of the last cut.
    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }

    /// Cuts of the mesh since the scene was made: what the tests count.
    pub fn cuts(&self) -> u64 {
        self.cuts
    }

    /// How the last cut split the faces.
    pub fn cut_stats(&self) -> CutStats {
        self.ws.cut_stats()
    }

    /// Tests only: the workspace of the cut, for its hooks (`CutWorkspace::refuse_curves`).
    #[cfg(test)]
    pub(crate) fn workspace_mut(&mut self) -> &mut CutWorkspace {
        &mut self.ws
    }

    /// The triangles of the piece pass.
    pub fn draw(&self) -> &PieceDraw {
        &self.draw
    }

    /// The pieces the draw shows apart, as last drawn: the selected one and the one under the
    /// hovering pointer, in the pieces mode only. What the garment tints when it hides the
    /// pieces (M4-b M4).
    pub fn marked(&self) -> (Option<PieceId>, Option<PieceId>) {
        self.draw_key
            .map_or((None, None), |k| (k.selected, k.hovered))
    }

    /// Colours the vertices of piece `id` in the draw by how much the pattern stretches the
    /// fabric there (D35, point 5): `strain` gives, per vertex of the cut mesh, the change of
    /// length as a signed fraction (positive: the pattern has more fabric than the body), or
    /// `None` for the plain colour of the piece. The alpha stays. Nothing if the piece is not
    /// drawn. The colours are those of the draw until it is rebuilt.
    pub fn tint(&mut self, id: PieceId, strain: impl Fn(u32) -> Option<f32>) {
        let draw = &mut self.draw;
        let Some(range) = draw
            .ranges
            .iter()
            .find(|(piece, _)| *piece == id)
            .map(|(_, r)| r.start as usize..r.end as usize)
        else {
            return;
        };
        let base = id.color_linear();
        for (colour, &v) in draw.colors[range.clone()]
            .iter_mut()
            .zip(&draw.source[range])
        {
            let rgb = strain(v).map_or(base, |s| {
                let (to, from, full) = if s > 0.0 {
                    (
                        theme::TINT_MORE,
                        theme::TINT_MORE_FROM,
                        theme::TINT_MORE_FULL,
                    )
                } else {
                    (
                        theme::TINT_LESS,
                        theme::TINT_LESS_FROM,
                        theme::TINT_LESS_FULL,
                    )
                };
                let t = ((s.abs() - from) / (full - from)).clamp(0.0, 1.0);
                [0, 1, 2].map(|k| base[k] + (to[k] - base[k]) * t)
            });
            let alpha = f32::from(colour[3]) / 255.0;
            *colour = theme::unorm(rgb, alpha);
        }
        draw.revision = draw.revision.wrapping_add(1);
        draw.layout_revision = draw.layout_revision.wrapping_add(1);
    }

    /// `true` if the curves that can cut have the paths the overlay was computed from, and
    /// the middle line cut with them if `centre`.
    fn same_paths(&self, curves: &CurveScene, centre: bool) -> bool {
        if centre != self.input_centre {
            return false;
        }
        let mut k = 0;
        let (mut start, mut node_start) = (0, 0);
        for curve in curves.curves().iter().filter(|c| cuts(c)) {
            let path = &curve.path().path;
            let nodes = &curve.path().node_index;
            let (Some(&key), Some(&end), Some(&closed), Some(&node_end)) = (
                self.input_keys.get(k),
                self.input_ends.get(k),
                self.input_closed.get(k),
                self.input_node_ends.get(k),
            ) else {
                return false;
            };
            let (end, node_end) = (end as usize, node_end as usize);
            if key != curve.id().0
                || closed != path.closed
                || self.input_points.get(start..end) != Some(&path.points[..])
                || self.input_nodes.get(node_start..node_end) != Some(&nodes[..])
            {
                return false;
            }
            (start, node_start) = (end, node_end);
            k += 1;
        }
        k == self.input_keys.len()
    }

    fn copy_paths(&mut self, curves: &CurveScene, centre: bool) {
        self.input_centre = centre;
        self.input_keys.clear();
        self.input_ends.clear();
        self.input_closed.clear();
        self.input_points.clear();
        self.input_nodes.clear();
        self.input_node_ends.clear();
        for curve in curves.curves().iter().filter(|c| cuts(c)) {
            let path = &curve.path().path;
            self.input_keys.push(curve.id().0);
            self.input_points.extend_from_slice(&path.points);
            self.input_ends.push(to_u32(self.input_points.len()));
            self.input_closed.push(path.closed);
            self.input_nodes.extend_from_slice(&curve.path().node_index);
            self.input_node_ends.push(to_u32(self.input_nodes.len()));
        }
    }

    /// Overlays the curves and cuts the body; leaves out and cuts again without the curves
    /// the triangulation refuses. Sets the problems of the curves.
    fn cut(&mut self, body: &BodyScene, curves: &CurveScene, centre: Option<&[SurfacePath; 2]>) {
        let _span = tracing::info_span!("cut").entered();
        self.keep_before(centre.is_some());
        let topo = body.topology();
        let mut list: Vec<CutCurve<'_>> = recycle(std::mem::take(&mut self.curve_buf));
        let mut nodes: Vec<&[u32]> = recycle_nodes(std::mem::take(&mut self.node_buf));
        self.excluded.clear();
        let mut result = Ok(());
        for _ in 0..MAX_CUT_ROUNDS {
            list.clear();
            nodes.clear();
            let excluded = &self.excluded;
            let cutting = || {
                curves
                    .curves()
                    .iter()
                    .filter(|c| cuts(c) && !excluded.contains(&c.id().0))
            };
            list.extend(cutting().map(|c| CutCurve {
                key: c.id().0,
                path: &c.path().path,
            }));
            // The nodes of the lines: a V of one line turns at its apex, wherever the apex is
            // (review M3-a-1, A1). The centres, after them, have none.
            nodes.extend(cutting().map(|c| &c.path().node_index[..]));
            // After the curves: their ids are larger than any line's, and the keys go up.
            if let Some(paths) = centre {
                list.extend(
                    crate::scene::mirror::CENTRES
                        .iter()
                        .zip(paths)
                        .filter(|(id, _)| !excluded.contains(&id.0))
                        .map(|(id, path)| CutCurve { key: id.0, path }),
                );
            }
            overlay_with_nodes(topo, &list, &nodes, &mut self.ws, &mut self.overlay);
            result = cut(
                topo,
                body.positions(),
                &self.overlay,
                &mut self.ws,
                &mut self.mesh,
            );
            match result {
                Err(CutError::Unsplittable { curve, .. }) if !self.excluded.contains(&curve) => {
                    tracing::debug!(curve, "curve left out of the cut");
                    self.excluded.push(curve);
                }
                Ok(()) | Err(_) => break,
            }
        }
        self.curve_buf = recycle(list);
        self.node_buf = recycle_nodes(nodes);
        self.cut_body = Some(body.revision());
        self.mesh_state = if result.is_ok() {
            MeshState::Ok
        } else {
            MeshState::Failed
        };
        self.cuts += 1;
        if let Err(err) = result {
            self.whole = None;
            tracing::warn!(%err, "the body could not be cut: the pieces wait");
        }
        self.set_problems(curves);
    }

    /// Puts the last cut aside, if the user began to move the lines since ([`Before`]), and makes room
    /// for the next: `centre` whether the middle line cuts it.
    fn keep_before(&mut self, centre: bool) {
        let before = &mut self.before;
        if before.wanted && !before.held {
            before.held = true;
            before.centre = self.whole.take();
            if before.centre.is_some() {
                if before.copied {
                    before.mesh.clone_from(&self.mesh);
                } else {
                    std::mem::swap(&mut before.mesh, &mut self.mesh);
                }
                before.owners.clear();
                before.owners.extend(self.regions.iter().map(|r| r.owner));
            }
        }
        self.whole = Some(centre);
    }

    /// Whether two pieces are in one area.
    pub(super) fn has_twins(&self) -> bool {
        let twin = |s: &PieceState| matches!(s.status, PieceStatus::Twin { .. });
        self.states.iter().any(twin)
    }

    /// Whether piece `id` is in one area with another.
    pub(super) fn shares_area(&self, id: PieceId) -> bool {
        self.region(id).is_some_and(|region| {
            let mut others = self.states.iter().filter(|s| s.id != id);
            others.any(|s| s.region == region)
        })
    }

    /// Whether the middle line cut the last cut.
    pub(super) fn cuts_centre(&self) -> bool {
        self.whole == Some(true)
    }

    /// The area of `region` on the body, mm², if it has no piece and holds no more of head, hands and
    /// feet than a piece may. Mostly there it is no less a part of the piece it was cut off, and makes one
    /// that says it cannot be worn ([`PieceStatus::NotWearable`]): its cloth does not go without a word.
    pub(super) fn free_region(&self, region: u32) -> Option<f64> {
        let region = self.regions.get(region as usize)?;
        let on_body = region.blocked_mm2 <= NOT_WEARABLE_TOLERANCE_MM2;
        (region.owner.is_none() && on_body).then_some(region.area_mm2)
    }

    /// Where vertex `v` of the cut is on the body.
    pub(super) fn cut_position(&self, v: u32) -> Option<Vec3A> {
        self.pos.get(v as usize).copied()
    }

    /// No problems: they were those of other paths.
    fn clear_problems(&mut self) {
        if !self.problems.is_empty() {
            self.problems.clear();
            self.problems_revision = self.problems_revision.wrapping_add(1);
            self.changes.insert(PiecesChanges::PROBLEMS);
        }
    }

    fn set_problems(&mut self, curves: &CurveScene) {
        let next = &mut self.problems_next;
        next.clear();
        // The centres are not lines of the user: nothing to tell about them.
        for &(key, defect) in self.overlay.defects() {
            if CurveId(key).is_centre() {
                continue;
            }
            let (problem, point) = match defect {
                CurveDefect::SelfContact { point } => (CurveProblem::SelfContact, Some(point)),
                CurveDefect::Overlap { point, .. } => (CurveProblem::Overlap, Some(point)),
                // A path that is not valid cannot be inserted either; the engine makes none.
                CurveDefect::Invalid { point } => (CurveProblem::Unsplittable, Some(point)),
                CurveDefect::Unsplittable { .. } => (CurveProblem::Unsplittable, None),
            };
            let id = CurveId(key);
            let at = point.and_then(|i| {
                let points = &curves.get(id)?.path().path.points;
                points.get(usize::try_from(i).ok()?).copied()
            });
            next.push(CurveWarning { id, problem, at });
        }
        next.extend(
            self.excluded
                .iter()
                .filter(|&&key| !CurveId(key).is_centre())
                .map(|&key| CurveWarning {
                    id: CurveId(key),
                    problem: CurveProblem::Unsplittable,
                    at: None,
                }),
        );
        // Of two warnings of one curve, the one with a point stays.
        next.sort_unstable_by_key(|w| (w.id, w.at.is_none()));
        next.dedup_by_key(|w| w.id);
        if self.problems != self.problems_next {
            std::mem::swap(&mut self.problems, &mut self.problems_next);
            self.problems_revision = self.problems_revision.wrapping_add(1);
            self.changes.insert(PiecesChanges::PROBLEMS);
        }
    }

    /// Zones and disc test of every region of the new cut (D33, D34).
    fn region_topology(&mut self, body: &BodyScene) {
        let mesh = &self.mesh;
        let topo = &mesh.topo;
        let zones = &body.asset().zones;
        let regions = mesh.region_count as usize;
        self.counts.clear();
        self.counts.resize(regions, RegionCount::default());
        self.vertex_flags.clear();
        self.vertex_flags.resize(topo.vertex_count() as usize, 0);

        for (f, &region) in mesh.region.iter().enumerate() {
            let Some(count) = self.counts.get_mut(region as usize) else {
                continue;
            };
            count.faces += 1;
            let parent = mesh.parent.get(f).map_or(FaceId(NONE), |&p| p);
            count.zone = count
                .zone
                .union(zones.get(parent.index()).copied().unwrap_or(FaceZone::NONE));
            let face = FaceId(u32::try_from(f).unwrap_or(NONE));
            for corner in 0..3 {
                let h = topo.halfedge(face, corner);
                let inside = topo.twin(h).is_some_and(|t| {
                    mesh.region.get(topo.face_of(t).index()) == Some(&region) && !mesh.is_cut(h)
                });
                let flag = &mut self.vertex_flags[topo.origin(h).index()];
                if inside {
                    count.inner_halfedges += 1;
                    if *flag == 0 {
                        *flag = 1;
                    }
                } else {
                    *flag = 2;
                }
            }
        }
        for (v, &flag) in self.vertex_flags.iter().enumerate() {
            if flag != 1 {
                continue;
            }
            let h = topo.vertex_halfedge(VertexId(u32::try_from(v).unwrap_or(NONE)));
            if let Some(count) = mesh
                .region
                .get(topo.face_of(h).index())
                .and_then(|&r| self.counts.get_mut(r as usize))
            {
                count.inner_vertices += 1;
            }
        }

        self.regions.clear();
        self.regions.extend(self.counts.iter().map(|c| {
            // χ = V − E + F with V = sectors and E = inner edges + border half-edges; the
            // border terms cancel: χ = inner vertices + F − inner half-edges / 2.
            let chi =
                i64::from(c.inner_vertices) + i64::from(c.faces) - i64::from(c.inner_halfedges / 2);
            Region {
                blocked: !c.zone.is_wearable(),
                wearable: c.zone.is_wearable(),
                disk: chi == 1,
                area_mm2: 0.0,
                blocked_mm2: 0.0,
                owner: None,
                centres: 0,
                heights: Region::NO_HEIGHTS,
                up: Vec3A::ZERO,
            }
        }));
        // The centres each region borders, sharers included: an arc of a line of the user
        // along the centre is the centre too.
        for (i, arc) in mesh.arcs.iter().enumerate() {
            let sharers = u32::try_from(i).map_or(&[][..], |i| mesh.arc_sharers(i));
            let bits = sharers
                .iter()
                .fold(centre_bit(arc.curve), |bits, s| bits | centre_bit(s.curve));
            if bits == 0 || arc.ignored {
                continue;
            }
            for side in arc.sides {
                if let Some(region) = self.regions.get_mut(side as usize) {
                    region.centres |= bits;
                }
            }
        }
    }

    /// The cut mesh on the current body: positions, normals, areas of the regions and whether
    /// they can be worn.
    fn positions(&mut self, body: &BodyScene) {
        let topo = body.topology();
        self.mesh.positions(topo, body.positions(), &mut self.pos);
        self.mesh.positions(topo, body.normals(), &mut self.nrm);
        for n in &mut self.nrm {
            *n = n.normalize_or_zero();
        }
        self.pos_revision = Some(body.revision());
        for region in &mut self.regions {
            region.area_mm2 = 0.0;
            region.blocked_mm2 = 0.0;
            region.heights = Region::NO_HEIGHTS;
            region.up = Vec3A::ZERO;
        }
        let zones = &body.asset().zones;
        let off_trunk = FaceZone::HEAD.union(FaceZone::HAND).union(FaceZone::ARM);
        let mesh = &self.mesh;
        for ((tri, &region), parent) in mesh
            .topo
            .triangles()
            .iter()
            .zip(&mesh.region)
            .zip(&mesh.parent)
        {
            let [a, b, c] = tri.map(|v| self.pos.get(v as usize).copied().unwrap_or(Vec3A::ZERO));
            if let Some(r) = self.regions.get_mut(region as usize) {
                let twice = (b - a).cross(c - a);
                let n = twice.normalize_or_zero();
                r.up += (Vec3A::Y - n * n.y) * (0.5 * twice.length());
                let area = f64::from(0.5 * twice.length());
                r.area_mm2 += area;
                if zones
                    .get(parent.index())
                    .is_some_and(|z| !z.intersects(off_trunk))
                {
                    let [low, high] = r.heights;
                    r.heights = [
                        low.min(a.y).min(b.y).min(c.y),
                        high.max(a.y).max(b.y).max(c.y),
                    ];
                }
                if r.blocked && zones.get(parent.index()).is_some_and(|z| !z.is_wearable()) {
                    r.blocked_mm2 += area;
                }
            }
        }
        for region in &mut self.regions {
            region.wearable = wearable(region.area_mm2, region.blocked_mm2);
        }
    }

    /// Finds the hems ([`PieceScene::hems`]) on the cut, its positions and the statuses: every
    /// arc between the region of a piece `Ok` and a region that is not one (the rule of the
    /// pattern, `refresh_kinds`), whose piece is above it as the pattern says it of a hem
    /// ([`hem_facing`]). Only the key of the arc counts, as the drop of the pattern is that
    /// of the oldest line along an edge. Sets [`PiecesChanges::MARKS`] when
    /// they changed; allocates nothing once the buffers have grown.
    fn refresh_hems(&mut self, usable: bool) {
        let mut next = std::mem::take(&mut self.hems_next);
        next.clear();
        if usable {
            let mesh = &self.mesh;
            let topo = &mesh.topo;
            let tris = topo.triangles();
            let pos = &self.pos;
            let centroid = |f: FaceId| {
                tris.get(f.index()).map_or(Vec3A::ZERO, |t| {
                    t.iter()
                        .map(|&v| pos.get(v as usize).copied().unwrap_or(Vec3A::ZERO))
                        .sum::<Vec3A>()
                        / 3.0
                })
            };
            let on_table = |region: u32| {
                self.regions
                    .get(region as usize)
                    .and_then(|r| r.owner)
                    .filter(|&id| self.status(id).0 == PieceStatus::Ok)
            };
            for (a, arc) in mesh.arcs.iter().enumerate() {
                let [left, right] = arc.sides;
                if arc.ignored || left == right {
                    continue;
                }
                let (piece, region) = match (on_table(left), on_table(right)) {
                    (Some(p), None) => (p, left),
                    (None, Some(p)) => (p, right),
                    _ => continue,
                };
                let edges = mesh.arc_edges(u32::try_from(a).unwrap_or(NONE));
                let (Some(&first), Some(&last)) = (edges.first(), edges.last()) else {
                    continue;
                };
                // From the piece to the other side, summed along the arc.
                let mut out = Vec3A::ZERO;
                for &h in edges {
                    let Some(t) = topo.twin(h) else {
                        continue;
                    };
                    let (fh, ft) = (topo.face_of(h), topo.face_of(t));
                    let step = centroid(ft) - centroid(fh);
                    out += if mesh.region.get(fh.index()) == Some(&region) {
                        step
                    } else {
                        -step
                    };
                }
                let at = |v: VertexId| pos.get(v.index()).copied().unwrap_or(Vec3A::ZERO);
                let chord = at(topo.dest(last)) - at(topo.origin(first));
                let up = self.regions.get(region as usize).map_or(Vec3A::Y, |r| r.up);
                if is_hem(hem_facing(out, chord, up)) {
                    next.push(HemLine {
                        curve: CurveId(arc.curve),
                        piece,
                    });
                }
            }
            next.sort_unstable();
            next.dedup();
        }
        if next != self.hems {
            std::mem::swap(&mut self.hems, &mut next);
            self.changes.insert(PiecesChanges::MARKS);
        }
        self.hems_next = next;
    }

    /// Finds the cuts into pieces on the table ([`PieceScene::inner_cuts`]): every arc that is
    /// not ignored, has the region of a piece `Ok` on both sides, and has an end no other cut
    /// edge reaches. The cut ignores the chains shorter than `TAIL_MIN_MM`; the length told
    /// is that of the arc at the free end, the whole chain unless a curve joins or leaves it
    /// on the way. Only the key of the arc counts, as for the hems. Sets [`PiecesChanges::MARKS`]
    /// when they changed; allocates nothing once the buffers have grown.
    fn refresh_inner_cuts(&mut self, usable: bool) {
        let mut next = std::mem::take(&mut self.inner_cuts_next);
        next.clear();
        if usable {
            let mesh = &self.mesh;
            let topo = &mesh.topo;
            let free = |v: VertexId| {
                !topo.is_boundary_vertex(v)
                    && topo.outgoing(v).filter(|&h| mesh.is_cut(h)).count() == 1
            };
            for (a, arc) in mesh.arcs.iter().enumerate() {
                let [left, right] = arc.sides;
                let curve = CurveId(arc.curve);
                if arc.ignored || left != right || curve.is_centre() {
                    continue;
                }
                let Some(piece) = self
                    .regions
                    .get(left as usize)
                    .and_then(|r| r.owner)
                    .filter(|&id| self.status(id).0 == PieceStatus::Ok)
                else {
                    continue;
                };
                let edges = mesh.arc_edges(u32::try_from(a).unwrap_or(NONE));
                let (Some(&first), Some(&last)) = (edges.first(), edges.last()) else {
                    continue;
                };
                for end in [topo.origin(first), topo.dest(last)] {
                    if free(end)
                        && let Some(&at) = mesh.origin.get(end.index())
                    {
                        next.push(InnerCut {
                            curve,
                            piece,
                            at,
                            length_mm: arc.length_mm,
                        });
                    }
                }
            }
            // Arcs are by key, then along the curve: stable by curve keeps that order.
            next.sort_by_key(|c| (c.curve, c.piece));
        }
        if next != self.inner_cuts {
            std::mem::swap(&mut self.inner_cuts, &mut next);
            self.changes.insert(PiecesChanges::MARKS);
        }
        self.inner_cuts_next = next;
    }

    /// `true` if `pieces` has the ids and seeds the statuses were resolved for.
    fn same_pieces(&self, pieces: &Pieces) -> bool {
        self.states.len() == pieces.len()
            && self
                .states
                .iter()
                .zip(pieces.ids().iter().zip(pieces.seeds()))
                .all(|(s, (&id, &seed))| s.id == id && same_bits(s.seed, seed))
    }

    /// The region, owner and status of every piece.
    fn resolve(&mut self, body: &BodyScene, pieces: &Pieces, usable: bool) {
        for region in &mut self.regions {
            region.owner = None;
        }
        let mut next = std::mem::take(&mut self.states_next);
        next.clear();
        for (&id, &seed) in pieces.ids().iter().zip(pieces.seeds()) {
            let region = if usable {
                body.surface_point(seed)
                    .and_then(|p| self.mesh.region_at(p))
                    .filter(|&r| (r as usize) < self.regions.len())
            } else {
                None
            };
            let (status, area_mm2) = match region {
                None => (PieceStatus::Waiting, 0.0),
                Some(r) => {
                    let r = &mut self.regions[r as usize];
                    if let Some(of) = r.owner {
                        (PieceStatus::Twin { of }, 0.0)
                    } else {
                        r.owner = Some(id);
                        r.state()
                    }
                }
            };
            next.push(PieceState {
                id,
                seed,
                region: region.unwrap_or(NONE),
                status,
                area_mm2,
            });
        }
        let same = |a: &PieceState, b: &PieceState| {
            a.id == b.id && a.region == b.region && a.status == b.status
        };
        let statuses = self.states != next;
        let layout = self.states.len() != next.len()
            || !self.states.iter().zip(&next).all(|(a, b)| same(a, b));
        self.states_next = std::mem::replace(&mut self.states, next);
        if layout {
            self.layout += 1;
        }
        self.changes
            .insert_if(PiecesChanges::STATUSES, statuses || layout);
    }

    /// Rebuilds the draw when what it shows changed; otherwise rewrites its positions if the
    /// body moved.
    fn refresh_draw(&mut self, look: &PieceLook, usable: bool, moved: bool) {
        let key = self.draw_key(look, usable);
        if self.draw_key != Some(key) {
            self.draw_key = Some(key);
            self.rebuild_draw(&key, usable);
        } else if moved {
            let draw = &mut self.draw;
            for ((p, n), &s) in draw
                .positions
                .iter_mut()
                .zip(&mut draw.normals)
                .zip(&draw.source)
            {
                *p = self.pos.get(s as usize).copied().unwrap_or(Vec3A::ZERO);
                *n = self.nrm.get(s as usize).copied().unwrap_or(Vec3A::ZERO);
            }
            draw.revision = draw.revision.wrapping_add(1);
        }
    }

    /// What the draw shows for `look`, with the pieces as last resolved.
    fn draw_key(&self, look: &PieceLook, usable: bool) -> DrawKey {
        let pieces_mode = look.mode == Mode::Pieces;
        let hover = if usable && pieces_mode {
            look.hover.and_then(|p| self.target_region(p))
        } else {
            None
        };
        let (hovered, hover_region) = match hover {
            Some((region, r)) => match r.owner {
                Some(id) => (Some(id), NONE),
                None if r.wearable => (None, region),
                None => (None, NONE),
            },
            None => (None, NONE),
        };
        DrawKey {
            layout: self.layout,
            mode: look.mode,
            selected: look.selected.filter(|_| pieces_mode),
            hovered,
            hover_region,
        }
    }

    /// The region under `p` and what is known of it.
    fn target_region(&self, p: SurfacePoint) -> Option<(u32, Region)> {
        let region = self.mesh.region_at(p)?;
        self.regions.get(region as usize).map(|r| (region, *r))
    }

    fn rebuild_draw(&mut self, key: &DrawKey, usable: bool) {
        let draw = &mut self.draw;
        draw.positions.clear();
        draw.normals.clear();
        draw.colors.clear();
        draw.indices.clear();
        draw.source.clear();
        draw.ranges.clear();
        draw.revision = draw.revision.wrapping_add(1);
        draw.layout_revision = draw.layout_revision.wrapping_add(1);
        if !usable {
            return;
        }
        let vertices = self.pos.len();
        if self.remap.len() < vertices {
            self.remap.resize(vertices, NONE);
        }
        let mut out = DrawOut {
            mesh: &self.mesh,
            pos: &self.pos,
            nrm: &self.nrm,
            remap: &mut self.remap,
            draw,
        };
        let pieces_mode = key.mode == Mode::Pieces;
        for state in &self.states {
            if state.status != PieceStatus::Ok {
                continue;
            }
            // In the pattern mode the pieces are what is looked at: as opaque as in the
            // pieces mode, and tinted by the pattern scene.
            let alpha = if key.mode == Mode::Pattern {
                theme::PIECE_ALPHA
            } else if !pieces_mode {
                theme::PIECE_ALPHA_FAINT
            } else if key.selected == Some(state.id) {
                theme::PIECE_ALPHA_SELECTED
            } else if key.hovered == Some(state.id) {
                theme::PIECE_ALPHA_HOVER
            } else {
                theme::PIECE_ALPHA
            };
            let start = to_u32(out.draw.source.len());
            out.region(state.region, theme::unorm(state.id.color_linear(), alpha));
            let end = to_u32(out.draw.source.len());
            out.draw.ranges.push((state.id, start..end));
        }
        if key.hover_region != NONE {
            let colour = theme::unorm(theme::REGION_HOVER, theme::REGION_HOVER_ALPHA);
            out.region(key.hover_region, colour);
        }
    }
}

/// Writes regions into the draw.
struct DrawOut<'a> {
    mesh: &'a CutMesh,
    pos: &'a [Vec3A],
    nrm: &'a [Vec3A],
    remap: &'a mut [u32],
    draw: &'a mut PieceDraw,
}

impl DrawOut<'_> {
    /// Appends the faces of `region` in `colour`, sharing the vertices inside it.
    fn region(&mut self, region: u32, colour: [u8; 4]) {
        let draw = &mut *self.draw;
        let start = draw.source.len();
        let triangles = self.mesh.topo.triangles();
        for &face in self.mesh.region_faces(region) {
            let Some(tri) = triangles.get(face.index()) else {
                continue;
            };
            for &v in tri {
                let Some(slot) = self.remap.get_mut(v as usize) else {
                    continue;
                };
                if *slot == NONE {
                    *slot = u32::try_from(draw.source.len()).unwrap_or(NONE);
                    draw.source.push(v);
                    draw.positions
                        .push(self.pos.get(v as usize).copied().unwrap_or(Vec3A::ZERO));
                    draw.normals
                        .push(self.nrm.get(v as usize).copied().unwrap_or(Vec3A::ZERO));
                    draw.colors.push(colour);
                }
                draw.indices.push(*slot);
            }
        }
        for &v in &draw.source[start..] {
            if let Some(slot) = self.remap.get_mut(v as usize) {
                *slot = NONE;
            }
        }
    }
}

/// `true` if the curve has a path that can take part in the cut.
fn cuts(curve: &DerivedCurve) -> bool {
    curve.error().is_none() && !curve.path().path.points.is_empty()
}

/// The empty vector `v` with another lifetime, keeping its allocation: the curves of a cut
/// borrow the curve scene for the cut only, and the buffer outlives them.
fn recycle<'a, 'b>(mut v: Vec<CutCurve<'a>>) -> Vec<CutCurve<'b>> {
    v.clear();
    // Collecting a by-value iterator of a vector into a vector of a type of the same size and
    // alignment reuses the allocation (std's in-place collect); the vector is empty, so the
    // closure never runs. `tests/no_alloc.rs` checks that nothing is allocated.
    v.into_iter()
        .map(|_| -> CutCurve<'b> { unreachable!("the vector is empty") })
        .collect()
}

/// [`recycle`] for the nodes of the curves of a cut.
fn recycle_nodes<'a, 'b>(mut v: Vec<&'a [u32]>) -> Vec<&'b [u32]> {
    v.clear();
    v.into_iter()
        .map(|_| -> &'b [u32] { unreachable!("the vector is empty") })
        .collect()
}

fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn same_bits(a: Anchor, b: Anchor) -> bool {
    a.face == b.face && a.u.to_bits() == b.u.to_bits() && a.v.to_bits() == b.v.to_bits()
}

#[cfg(test)]
#[path = "pieces_rounds.rs"]
mod rounds;
