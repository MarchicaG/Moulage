//! The garment on the body (D60–D63, D69; M4-T03): the pieces of the table meshed, sewn,
//! placed where they were cut from and packed for the GPU, while the switch "Addosso" is on;
//! and the distance field of the skin the garment collides with (D67, M4-T17).
//!
//! # Chain
//!
//! First the field of the skin (`mou_sim::sdf::SdfBuilder` on
//! [`BodyScene::skin_positions`], never the form or the ease), if the skin is not the one the
//! field was built for ([`BodyScene::skin_revision`]), with the points of the breasts made
//! blunt (`mou_sim::tip`, D203: the mesh of the cloth goes through a sharper one); then,
//! from the pieces of the seam table ([`PatternScene::seam_pieces`]), in that order:
//! `mou_sim::sew::edge_counts` (the two sides of every seam get one count), then per piece
//! `mou_sim::mesh::mesh_piece` on its opened outline ([`PatternScene::opened`]) and its
//! mirrored copy if it is cut twice, `mou_sim::sew::sew` (pairs and cords) and
//! `mou_sim::sew::loops` (the closed loops of free border, M4-T06b), per piece how far its
//! vertices are from the seams and the finished edges ([`crate::scene::trim`], M7: for the
//! renderer alone, [`DrapeScene::trim`]), per piece
//! `mou_sim::place::place_piece_on` (2 mm off the working surface, where it was cut from,
//! a lengthened hem hung down and out of the skin of that field, D80) and the copy mirrored, then `Sewing::set_start` with those positions, `Loops::classify` on
//! them (which loops the garment hangs from, D83) and `mou_sim::pack::pack_stiffened`: one
//! [`Garment`], every piece and copy in one vertex stream, with the tapes of its loops and
//! the weight of the high ones, a hinge across every seam and every hinge as stiff as the
//! layers of cloth there ([`DRAPE_STIFF`], D175: seams, hems, edges and the zips found just
//! before); last `mou_sim::pack::pack_touch`, the lists of the contact of cloth on cloth
//! ([`DRAPE_TOUCH`]).
//!
//! # When (D69)
//!
//! Only from a table that is settled ([`PatternScene::settled`]: never a preview) and with
//! no curve stale. The inputs are watched through a stamp: the revision of the table view
//! (which changes with any outline, seam, centre, gather or copy) and the revision of the
//! body. A new stamp builds again: a piece is meshed again only if its opened outline (to
//! the bit), the counts of its stretches or its centres changed; the pose and the packing
//! are always made again (a few milliseconds). The result is a function of the table and
//! the body alone: the bytes a new engine computes (rule 2 of the plan M4).
//!
//! # During a gesture (D68, M4-T23)
//!
//! While a gesture is open ([`DrapeInput::hold`]: a slider of the body or of the cut held, a
//! margin, a hem or an opening dragged on the table) a change of the inputs builds nothing,
//! not even the field: the garment is not ready ([`DrapeStatus::Preparing`]), so it is
//! neither drawn nor simulated, and the pieces are shown as with "Addosso" off. When the
//! gesture ends the build of the last inputs starts, the field first if the skin is new. A
//! gesture that has changed nothing yet leaves the garment as it is.
//!
//! The height of a waistband is of the renderer alone ([`crate::scene::worn_band`], D179): it is
//! not in the stamp ([`PatternScene::garment_revision`]) and follows the slider while it is held.
//!
//! # Another fabric (D72, D201)
//!
//! Nothing packed depends on the fabric (the masses in `pos.w` are areas, the weight of a
//! tape is cloth of the paper; the density, the stiffnesses and the friction are uniforms of
//! the solver): the garment built for a new fabric has the same bytes. But where it comes to
//! rest depends on where it started, so it is posed again ([`DrapeScene::request_pose`]).
//!
//! [`DrapeScene::request_wake`] only says that the garment where it is must move again (pulled
//! by the hand, a zip moved); [`DrapeScene::wakes`] counts it for the frame loop.
//!
//! # Work in each update
//!
//! With a clock the build goes in slices: units of work (the inputs and the counts, one
//! piece meshed, the sewing, one piece trimmed, one piece placed, the same piece taken out of itself, the packing, the lists of the contact, the
//! count of what crosses in the pose), each a few milliseconds. A slice runs at least one
//! unit, and the next only if, as long as it took last time, it fits twice over in what is
//! left of [`DRAPE_SLICE_MS`]; a unit never measured only starts a slice. So a slice is
//! longer than [`DRAPE_SLICE_MS`] only if one unit alone is: the placement of the largest
//! piece is the longest (some 4 ms for the skirt of the dress).
//! The field goes by the same rule in units of its own (under a millisecond each), up to
//! [`FIELD_SLICE_MS`] of the slice: some twenty slices for a new skin.
//! Without a clock (tests, an export) everything is done in the same update.
//!
//! # What comes out
//!
//! [`DrapeScene::garment`] and [`DrapeScene::field`] while [`DrapeScene::status`] is
//! [`DrapeStatus::Ready`], always of the same skin; [`DrapeScene::revision`], which grows
//! whenever the bytes of the garment change, the body or the field it was placed on changes,
//! or the pose is asked for again ([`DrapeScene::request_pose`]); and
//! [`DrapeScene::field_revision`], which grows with every new field: what the frame loop
//! uploads (M4-T09, M4-T17); [`DrapeScene::stiff_revision`], which grows instead of the
//! revision when the new garment is the old one but for how stiff its hinges are (a zip
//! moved): the frame loop writes the hinges alone and the garment, woken, goes on from
//! where it is. A garment that the frame loop found at rest
//! ([`DrapeScene::set_at_rest`]) is [`DrapeScene::at_rest`] until its revision moves, one it
//! found blown up or fallen off the body ([`DrapeScene::set_lost`]) [`DrapeScene::lost`]. A garment
//! that cannot be built says why ([`DrapeStatus::Failed`]): a piece that cannot be meshed
//! or placed, a seam that cannot be sewn or whose side has nothing to be sewn to
//! (`Sewing::unsewn`, `Sewing::unpaired`), no piece at all. Nothing half sewn is ever shown.
//!
//! # Memory
//!
//! Every buffer is kept from one build to the next (a piece removed leaves its slot to the
//! next new one, the garment is built in a second copy and swapped): an update with nothing
//! to do allocates nothing and costs a comparison of two stamps.

use std::borrow::Borrow;

use glam::{DVec3, Vec4};
use mou_pattern::hem::copy_piece;
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::seams::SeamKind;
use mou_pattern::sheet::CentreSide;
use mou_sim::color::{ColorOrder, ROUNDS_NONE};
use mou_sim::cross::{CrossWork, EVERY, crossings, crossings_apart, crossings_each, weld_classes};
use mou_sim::even::{EvenWorkspace, faces, mesh_even, write_image};
use mou_sim::mesh::{
    Diagonals, GRAIN_UP, MeshError, MeshInput, MeshWorkspace, STEP_MM, SimMesh, mesh_piece,
};
use mou_sim::pack::{
    Flounced, Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack_flounced,
    pack_taped, pack_touch,
};
use mou_sim::place::{OFFSET_MM, PlaceInput, PlaceWorkspace, Placed, part_piece, place_piece_on};
use mou_sim::sdf::{SdfBuilder, SdfGrid};
use mou_sim::sew::{EdgeCounts, Loops, SewPiece, Sewing, edge_counts, loops, sew_attached};
use mou_sim::tip::tip_ball;

use crate::pieces::{Copies, PieceId};
use crate::refs::LandmarkKey;
use crate::scene::body::BodyScene;
use crate::scene::collars::GarmentCollar;
use crate::scene::curves::ClockMs;
use crate::scene::elastics::ElasticAt;
use crate::scene::lattice::{self, PLAIN_DIAGONALS};
use crate::scene::pattern::PatternScene;
use crate::scene::smooth::{Around, AroundWork};
use crate::scene::trim::{
    SEAM_MM, SeamClosing, Sewn, TrimVertex, TrimWork, stiffen_beside, stiffness,
};
use crate::scene::worn_band::{BandedPiece, WornBands};
use crate::scene::worn_buttons::{ButtonWork, ButtonedPiece, LAP_TIMES, WornButtons};
use crate::scene::worn_collar::{CollarWork, WornCollars};
use crate::scene::worn_flounce::{FLOUNCE_PIECE, HostPiece, WornFlounce};
use crate::scene::worn_slit::{WornSlits, stiffness_beside};
use crate::scene::worn_zip::{WornZips, ZipPiece, ZipWork};
use crate::update::{DrapeUnavailable, FlounceLeftOut, PatternEdgeKind};

/// Most time a slice of the build takes, ms (budget `scene/drape_build_abito` of the plan).
pub const DRAPE_SLICE_MS: f64 = 6.0;

/// Makes the points of the breasts of `body` blunt in `field`, the field of its skin: they are
/// sharper than the mesh of the cloth can follow, and its triangles would go through them with
/// every corner outside ([`mou_sim::tip`], D203). Part of every field the scene builds.
pub fn blunt_breasts(field: &mut SdfGrid, body: &BodyScene) {
    let (positions, triangles) = (body.skin_positions(), body.topology().triangles());
    for key in [LandmarkKey::BustApexL, LandmarkKey::BustApexR] {
        if let Some(tip) = body.skin_landmark(key)
            && let Some(ball) = tip_ball(positions, triangles, tip)
        {
            field.add_ball(ball.centre.into(), ball.radius);
        }
    }
}

/// How far into a slice the units of the field may go, ms: the rule of the slices fills
/// what it is given to the brim (M4-T14 measured 5.98 of 6), so a millisecond is left over.
pub const FIELD_SLICE_MS: f64 = 5.0;

/// Seconds the rest metric grows and the seams close in (D61, D63, D80): the ramp of the
/// oracle and of the probes. The frame loop reads it.
pub const DRAPE_GROW_S: f32 = 1.5;

/// The cut of the squares of the lattice of a piece with no long seam on the bias (M4-T01,
/// D78): all squares cut the same way. The two pieces of a long seam on the bias are cut
/// like a chessboard ([`lattice`], D188).
pub const DRAPE_DIAGONALS: Diagonals = PLAIN_DIAGONALS;

/// The order the colours of the triangles are solved in (M4-T06, D78).
pub const DRAPE_TRI_ORDER: ColorOrder = ColorOrder::Ascending;

/// Rounds of iterated greedy on the colours of the triangles (M4-T06, D78): none, the
/// colours stay in the order the greedy gives them.
pub const DRAPE_TRI_ROUNDS: u32 = ROUNDS_NONE;

/// Substeps of the solver in every frame of the drape (D86). Read by the solver shaders.
pub const DRAPE_SUBSTEPS: u32 = 30;

/// Passes over the links (seams and pins) in every substep (D87). Read by the solver shaders.
pub const DRAPE_LINK_PASSES: u32 = 1;

/// The contact of cloth on cloth in the fall of the product (AC-D11, AC-T07): the lists it
/// reads are packed with every garment and the frame loop runs it. No switch in the UI,
/// nothing in the file; a test turns it off with `App::set_drape_touch`.
pub const DRAPE_TOUCH: bool = true;

/// The garment bends as it is made (M8, "rigidezza"): a hinge across every seam, and seams,
/// hems, finished edges and zips as many times as stiff as their layers
/// ([`crate::scene::trim::stiffness`], `mou_sim::pack::pack_stiffened`). No switch in the UI,
/// nothing in the file. `false` packs the garment of before, to the byte.
pub const DRAPE_STIFF: bool = true;

/// Steps without the contact at the start of a fall whose pose already crosses itself
/// ([`DrapeScene::pose_crosses`]): the contact remembers on which side of a layer the other
/// one is, so it would hold for good what is crossed when its lists are first made. The
/// sleeved bodice is posed so at the armpit from size 48 up (14 to 20 pairs, AC-T14), and
/// the first steps undo it. Measured on the GPU at 48 to 54 in Tela, Seta and Jersey, by the
/// steps waited (2026-12-22): 0, crossed in all twelve and half never at rest; 1, one of
/// twelve; 2, 3 and 4, none crossed and all at rest; 5 and more, the fall has begun to
/// cross it again. A pose that is clean has the contact from its first step.
pub const DRAPE_TOUCH_DELAY: u32 = 3;

/// What the garment is, as of the last update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrapeStatus {
    /// Not asked for.
    Off,
    /// Being built, or waiting for the table to settle.
    Preparing,
    /// Built: [`DrapeScene::garment`].
    Ready,
    /// It cannot be built from this table and body.
    Failed(DrapeUnavailable),
}

/// The inputs of [`DrapeScene::update`].
pub struct DrapeInput<'a> {
    pub body: &'a BodyScene,
    pub pattern: &'a PatternScene,
    /// The garment is wanted.
    pub on: bool,
    /// No curve is stale: the cut, so the table, is that of the current lines.
    pub curves_done: bool,
    /// Caps the work of the update at [`DRAPE_SLICE_MS`]; `None`: no cap.
    pub clock: Option<ClockMs>,
    /// A gesture is open (D68): inputs that changed are not built until it ends.
    pub hold: bool,
}

/// What the inputs were, as far as the build is concerned: the revision of the table view
/// and that of the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    view: u32,
    body: u32,
    /// The flounce ([`PatternScene::flounce_revision`]): the pieces of the garment do not depend on
    /// it.
    flounce: u32,
}

/// The next unit of work of a build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Idle,
    /// The field of the skin, in units of its own, when the skin is not that of the field.
    Field,
    /// The pieces, what the outlines do not say of them, the counts.
    Begin,
    /// Piece `i` meshed (if its inputs changed).
    Mesh(usize),
    /// The rings of the flounce, what they are sewn to and their step.
    Rings,
    /// Ring `i` of the flounce meshed; after the last, all again if they are too many vertices.
    Ring(usize),
    Sew,
    /// How far the vertices of piece `i` are from its seams and edges.
    Trim(usize),
    /// Piece `i` placed on the body.
    Place(usize),
    /// Piece `i`, just placed, taken out of itself where a fold of the body is tighter
    /// than the offset (`mou_sim::place::part_piece`), and its copy mirrored.
    Part(usize),
    /// The line of the flounce on the garment just posed.
    Stand,
    /// Ring `i` of the flounce placed from it, and its copy mirrored.
    PlaceRing(usize),
    /// The zips, the bands and the buttons on the garment.
    Find,
    Pack,
    /// The lists of the contact of cloth on cloth.
    Touch,
    /// Whether the pose crosses itself; then the garment goes in.
    Cross,
}

/// What the count of the pose of a garment said.
#[derive(Clone, Copy, Debug, Default)]
struct PoseCount {
    /// Whether two triangles cross where the garment is posed.
    crosses: bool,
    /// Whether that was counted between the pieces only ([`DrapeScene::groups`]).
    between: bool,
}

/// What a [`Slot`] is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlotId {
    /// A piece of the table.
    Piece(PieceId),
    /// A ring of the flounce (M8), along its line.
    Flounce(u32),
}

impl SlotId {
    /// The piece of the table, if it is one.
    fn piece(self) -> Option<PieceId> {
        match self {
            Self::Piece(id) => Some(id),
            Self::Flounce(_) => None,
        }
    }

    /// What the vertices say they are of.
    fn number(self) -> u32 {
        match self {
            Self::Piece(id) => id.0,
            Self::Flounce(k) => FLOUNCE_PIECE + k,
        }
    }
}

/// One piece of the garment, in the order of the seam table; then the rings of its flounce.
struct Slot {
    id: SlotId,
    /// Per stretch of the opened outline, what it is on the centre (may be empty).
    centre: Vec<Option<CentreKind>>,
    /// Per stretch, the ratio a free edge with "Arriccia" is gathered by, or 1.
    gather: Vec<f64>,
    /// Cut twice, the second mirrored.
    copy: bool,
    /// Per stretch, what the seam table says of it.
    sewn: Vec<Sewn>,
    /// Per vertex of `mesh` (and of its copy, the same).
    trim: Vec<TrimVertex>,
    /// The same on the traced side of the body, where it has slits the other side has not
    /// (M8); empty if there are none.
    trim_traced: Vec<TrimVertex>,
    /// Per vertex, how many times as stiff it is beside a slit ([`stiffness_beside`]), on the
    /// traced side and on the other; both empty without any.
    slit_stiff: [Vec<f32>; 2],
    /// The same beside a collar or a cuff, on both sides; empty without.
    band_stiff: Vec<f32>,
    mesh: SimMesh,
    copy_mesh: SimMesh,
    /// Which way the squares of its lattice are cut ([`lattice::cuts`], D188).
    diagonals: Diagonals,
    /// What `mesh` was made from: the opened outline, the counts, the centres, the cut.
    /// Valid only while `meshed`.
    meshed: bool,
    mesh_diagonals: Diagonals,
    mesh_outline: PatternPiece,
    mesh_counts: Vec<u32>,
    mesh_centre: Vec<Option<CentreKind>>,
    placed: Placed,
    copy_placed: Placed,
    /// Whether no two triangles of `placed` cross ([`mou_sim::place::Parted::clear`]).
    clear: bool,
    /// How long meshing and placing the piece took last time, ms; NaN: never measured.
    mesh_ms: f64,
    trim_ms: f64,
    place_ms: f64,
    part_ms: f64,
}

impl Slot {
    fn new(id: SlotId) -> Self {
        Self {
            id,
            centre: Vec::new(),
            gather: Vec::new(),
            copy: false,
            sewn: Vec::new(),
            trim: Vec::new(),
            trim_traced: Vec::new(),
            slit_stiff: [Vec::new(), Vec::new()],
            band_stiff: Vec::new(),
            mesh: SimMesh::new(),
            copy_mesh: SimMesh::new(),
            diagonals: PLAIN_DIAGONALS,
            meshed: false,
            mesh_diagonals: PLAIN_DIAGONALS,
            mesh_outline: PatternPiece::new(),
            mesh_counts: Vec::new(),
            mesh_centre: Vec::new(),
            placed: Placed::new(),
            copy_placed: Placed::new(),
            clear: false,
            mesh_ms: f64::NAN,
            trim_ms: f64::NAN,
            place_ms: f64::NAN,
            part_ms: f64::NAN,
        }
    }

    fn reuse(&mut self, id: SlotId) {
        self.id = id;
        self.meshed = false;
        self.clear = false;
        self.mesh_ms = f64::NAN;
        self.trim_ms = f64::NAN;
        self.place_ms = f64::NAN;
        self.part_ms = f64::NAN;
    }
}

impl Borrow<SimMesh> for Slot {
    fn borrow(&self) -> &SimMesh {
        &self.mesh
    }
}

/// The garment on the body. See the [module docs](self).
pub struct DrapeScene {
    slots: Vec<Slot>,
    spare: Vec<Slot>,
    /// How many of `slots` are pieces of the table: the first. The others are the rings of `flounce`.
    own: usize,
    /// What the pieces of the table were last meshed and posed for: the revisions of the table and
    /// of the body, and that of the field. While it holds they are left as they are.
    own_for: Option<(u32, u32, u64)>,
    flounce: WornFlounce,
    /// Why the garment being built is without the flounce of the pattern, and that built.
    leaving_out: Option<FlounceLeftOut>,
    left_out: Option<FlounceLeftOut>,
    /// The garment whose flounce fell and was refused ([`DrapeScene::refuse_flounce`]), and the revision
    /// of the field it fell on; `None` if none was.
    refused: Garment,
    refused_on: Option<u64>,
    counts: EdgeCounts,
    sewing: Sewing,
    /// The closed loops of free border of the garment as last sewn, classified on its pose.
    loops: Loops,
    mesh_ws: MeshWorkspace,
    even_ws: EvenWorkspace,
    place_ws: PlaceWorkspace,
    pack_ws: PackWorkspace,
    /// The pieces as the sewing reads them (borrowed for a call only; kept for capacity).
    sew_list: Vec<SewPiece<'static>>,
    /// The cut of the lattice of each piece ([`lattice::cuts`]), reused.
    cuts: Vec<Diagonals>,
    /// The meshes as the packing reads them (the same).
    pack_list: Vec<PackPiece<'static>>,
    /// The piece on the working surface: positions and normals of its vertices.
    on_pos: Vec<DVec3>,
    on_nrm: Vec<DVec3>,
    /// The pose of the whole garment, and the metric it starts from.
    positions: Vec<[f32; 3]>,
    metric0: Vec<[f32; 3]>,
    /// The same positions as the sewing wants them.
    start: Vec<Vec4>,
    /// Per vertex of the garment being packed, how many times as stiff as its cloth.
    stiff: Vec<f32>,
    garment: Garment,
    next: Garment,
    trim_work: TrimWork,
    /// The slits of the garment being built (M8).
    slits: WornSlits,
    /// One per vertex of `garment`, and of `next`.
    trim: Vec<TrimVertex>,
    next_trim: Vec<TrimVertex>,
    /// The triangles that close the seams of `garment`, and of `next`.
    closing: SeamClosing,
    next_closing: SeamClosing,
    /// The neighbours of every vertex on the lattice ([`crate::scene::smooth`]), of the garment
    /// and of the next.
    around: Vec<Around>,
    next_around: Vec<Around>,
    around_work: AroundWork,
    zip_work: ZipWork,
    /// The zips of `garment`, and of `next`; and what grows whenever the first change.
    zips: WornZips,
    next_zips: WornZips,
    /// With a fly, the zips of `next` with the one it covers: how stiff it is. Empty without.
    all_zips: WornZips,
    zip_revision: u64,
    /// The same of its waistbands, and of its trim.
    bands: WornBands,
    next_bands: WornBands,
    band_revision: u64,
    /// The same of its shirt collars; and how deep the fall of each is, mm.
    collar_work: CollarWork,
    collars: WornCollars,
    next_collars: WornCollars,
    collar_revision: u64,
    collar_falls: Vec<f64>,
    /// The same of its buttons; and per vertex of `next`, how many times as stiff it is for
    /// their laps, empty without any.
    button_work: ButtonWork,
    buttons: WornButtons,
    next_buttons: WornButtons,
    button_revision: u64,
    lap_stiff: Vec<f32>,
    trim_revision: u64,
    /// Grows whenever `garment` changes in nothing but how stiff its hinges are.
    stiff_revision: u64,
    revision: u64,
    /// The field of the skin: built in `builder`, swapped into `field` when done.
    builder: SdfBuilder,
    field: SdfGrid,
    /// The skin revision of `field`, and the one `builder` is building for.
    field_for: Option<u32>,
    field_building: Option<u32>,
    /// Grows with every new `field`; 0 before the first.
    field_revision: u64,
    /// The field revision and the body revision the garment was placed on.
    garment_field: u64,
    garment_body: Option<u32>,
    /// What the count of the pose of `garment` said.
    posed: PoseCount,
    cross_ws: CrossWork,
    weld: Vec<u32>,
    /// Per triangle of the garment, its group for the count between the pieces.
    groups: Vec<u32>,
    /// The revision of the garment the frame loop found at rest.
    rest_for: Option<u64>,
    /// Grows with every wake asked for ([`DrapeScene::request_wake`]).
    wakes: u64,
    /// The revision of the garment the frame loop stopped without a rest, and why: blown up
    /// (D94b) or fallen off the body (M4-b M3).
    lost_for: Option<(u64, DrapeUnavailable)>,
    status: DrapeStatus,
    phase: Phase,
    /// What the garment, or the failure, was made for; and what the build under way is for.
    built_for: Option<Stamp>,
    building: Option<Stamp>,
    /// The next garment bumps the revision even if its bytes are the same.
    pose: bool,
    /// The last build that finished gave a garment (not a failure): a garment with the same
    /// bytes is then the one on the GPU, and keeps its revision.
    good: bool,
    builds: u64,
    meshes_made: u64,
    /// Rings of the flounce meshed: not among the pieces of `meshes_made`.
    rings_made: u64,
    /// Pieces of the table posed.
    poses_made: u64,
    /// The step of the cloth: [`STEP_MM`] in the product (D77); another only for a
    /// measurement ([`DrapeScene::set_step_mm`]).
    step_mm: f64,
    /// How long the units took last time, with a clock.
    cost: Costs,
}

/// How long the units of the build took the last time they ran, ms; NaN: never measured.
struct Costs {
    begin: f64,
    rings: f64,
    stand: f64,
    find: f64,
    sew: f64,
    pack: f64,
    touch: f64,
    cross: f64,
    /// The steps between phases.
    none: f64,
}

impl Default for DrapeScene {
    fn default() -> Self {
        Self::new()
    }
}

impl DrapeScene {
    /// Nothing worn.
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            spare: Vec::new(),
            own: 0,
            own_for: None,
            flounce: WornFlounce::default(),
            leaving_out: None,
            left_out: None,
            refused: Garment::default(),
            refused_on: None,
            counts: EdgeCounts::new(),
            sewing: Sewing::new(),
            loops: Loops::new(),
            mesh_ws: MeshWorkspace::new(),
            even_ws: EvenWorkspace::default(),
            place_ws: PlaceWorkspace::new(),
            pack_ws: PackWorkspace::new(),
            sew_list: Vec::new(),
            cuts: Vec::new(),
            pack_list: Vec::new(),
            on_pos: Vec::new(),
            on_nrm: Vec::new(),
            positions: Vec::new(),
            metric0: Vec::new(),
            start: Vec::new(),
            stiff: Vec::new(),
            garment: Garment::new(),
            next: Garment::new(),
            trim_work: TrimWork::new(),
            slits: WornSlits::default(),
            trim: Vec::new(),
            next_trim: Vec::new(),
            closing: SeamClosing::new(),
            next_closing: SeamClosing::new(),
            around: Vec::new(),
            next_around: Vec::new(),
            around_work: AroundWork::default(),
            zip_work: ZipWork::new(),
            zips: WornZips::default(),
            next_zips: WornZips::default(),
            all_zips: WornZips::default(),
            zip_revision: 0,
            bands: WornBands::default(),
            next_bands: WornBands::default(),
            band_revision: 0,
            collar_work: CollarWork::new(),
            collars: WornCollars::default(),
            next_collars: WornCollars::default(),
            collar_revision: 0,
            collar_falls: Vec::new(),
            button_work: ButtonWork::new(),
            buttons: WornButtons::default(),
            next_buttons: WornButtons::default(),
            button_revision: 0,
            lap_stiff: Vec::new(),
            trim_revision: 0,
            stiff_revision: 0,
            revision: 0,
            builder: SdfBuilder::new(),
            field: SdfGrid::new(),
            field_for: None,
            field_building: None,
            field_revision: 0,
            garment_field: 0,
            garment_body: None,
            posed: PoseCount::default(),
            cross_ws: CrossWork::new(),
            weld: Vec::new(),
            groups: Vec::new(),
            rest_for: None,
            wakes: 0,
            lost_for: None,
            status: DrapeStatus::Off,
            phase: Phase::Idle,
            built_for: None,
            building: None,
            pose: false,
            good: false,
            builds: 0,
            meshes_made: 0,
            rings_made: 0,
            poses_made: 0,
            step_mm: STEP_MM,
            cost: Costs {
                begin: f64::NAN,
                rings: f64::NAN,
                stand: f64::NAN,
                find: f64::NAN,
                sew: f64::NAN,
                pack: f64::NAN,
                touch: f64::NAN,
                cross: f64::NAN,
                none: 0.0,
            },
        }
    }

    /// Brings the garment up to date, within the budget. See the [module docs](self).
    pub fn update(&mut self, input: &DrapeInput<'_>) {
        if !input.on {
            self.phase = Phase::Idle;
            self.building = None;
            self.status = DrapeStatus::Off;
            return;
        }
        let stamp = Stamp {
            view: input.pattern.garment_revision(),
            body: input.body.revision(),
            flounce: input.pattern.flounce_revision(),
        };
        // The height of a waistband is of the renderer alone: it follows a slider still held.
        if self.bands.set_heights(input.pattern.bands()) {
            self.band_revision += 1;
        }
        let settled = input.curves_done && input.pattern.settled();
        if self.built_for == Some(stamp) && !self.pose {
            // So is the fall of a collar, whose lines are laid again on the meshes of the garment.
            let falls = input.pattern.collars().held().map(|c| c.fall_mm.to_bits());
            if self.good && !falls.eq(self.collar_falls.iter().map(|f| f.to_bits())) {
                self.lay_collars(input.pattern);
                self.take_collars();
            }
            // Up to date: the garment, or why there is none.
            if self.status == DrapeStatus::Off || self.status == DrapeStatus::Preparing {
                self.status = self.outcome();
            }
            return;
        }
        if !settled || input.hold {
            // The table moves, or a gesture is open: what is built would be a preview, or
            // data half way through the gesture (D68). Wait for it.
            self.phase = Phase::Idle;
            self.building = None;
            self.status = DrapeStatus::Preparing;
            return;
        }
        if self.building != Some(stamp) {
            self.building = Some(stamp);
            // Never a garment placed on the field of another skin.
            self.phase = if self.field_for == Some(input.body.skin_revision()) {
                Phase::Begin
            } else {
                Phase::Field
            };
        }
        self.status = DrapeStatus::Preparing;
        let _span = tracing::info_span!("drape.build").entered();
        let start = input.clock.map(|now| now());
        let mut before = start;
        loop {
            if self.phase == Phase::Field {
                if !self.field_slice(input, start) {
                    return;
                }
                before = input.clock.map(|now| now());
                if let (Some(start), Some(after)) = (start, before) {
                    let next = self.predicted();
                    if next.is_nan() || after - start + 2.0 * next > DRAPE_SLICE_MS {
                        return;
                    }
                }
                continue;
            }
            let phase = self.phase;
            let failed = self.unit(input);
            let after = input.clock.map(|now| now());
            if let (Some(before), Some(after)) = (before, after) {
                *self.cost_of(phase) = after - before;
            }
            before = after;
            if let Err(why) = failed {
                tracing::warn!(?why, "the garment cannot be worn");
                self.fail(why, stamp);
                return;
            }
            if self.phase == Phase::Idle {
                self.built_for = Some(stamp);
                self.building = None;
                self.status = DrapeStatus::Ready;
                self.good = true;
                return;
            }
            // The next unit only if it fits in the slice twice over, as it took last time;
            // one never measured only at the start of a slice.
            if let (Some(start), Some(after)) = (start, after) {
                let next = self.predicted();
                if next.is_nan() || after - start + 2.0 * next > DRAPE_SLICE_MS {
                    return;
                }
            }
        }
    }

    /// The field of the skin of `body` built now, in one go, if it is not that one already:
    /// for the benchmarks of the garment alone ([`DrapeScene::update`] builds it in slices).
    pub fn build_field(&mut self, body: &BodyScene) {
        let skin = body.skin_revision();
        if self.field_for == Some(skin) {
            return;
        }
        let (positions, triangles) = (body.skin_positions(), body.topology().triangles());
        self.builder.start(positions, triangles);
        self.builder.advance(positions, triangles, u32::MAX);
        self.take_field(skin, body);
    }

    /// Grows whenever the garment changes in nothing but how stiff its hinges are (a zip
    /// moved along its seam, `Garment::same_but_stiffness`): [`DrapeScene::revision`] stays,
    /// so the garment is not posed again; the frame loop writes the hinges over those on the
    /// GPU and the garment, woken ([`DrapeScene::wakes`]), goes on from where it is.
    pub fn stiff_revision(&self) -> u64 {
        self.stiff_revision
    }

    /// The pose is asked for again: the next garment built is new even with the same bytes,
    /// and it is built at the next update ("Rimetti addosso", the switch turned on, another
    /// fabric).
    pub fn request_pose(&mut self) {
        self.pose = true;
        self.built_for = None;
        self.building = None;
        self.phase = Phase::Idle;
    }

    /// The garment where it is must move again: the hand pulls it, or its hinges changed.
    /// Nothing is built: the revision stays, the garment is no longer at rest, and
    /// [`DrapeScene::wakes`] grows for the frame loop.
    pub fn request_wake(&mut self) {
        self.wakes += 1;
        self.rest_for = None;
    }

    /// Whether the garment of [`DrapeScene::garment`] crosses itself where it is posed: the
    /// frame loop starts its contact [`DRAPE_TOUCH_DELAY`] steps late.
    pub fn pose_crosses(&self) -> bool {
        self.posed.crosses
    }

    /// Whether [`DrapeScene::pose_crosses`] was counted between the pieces only: every piece
    /// was found clear of itself when it was placed. The answer is the one of the count of
    /// every pair; a test compares them.
    pub fn pose_counted_between(&self) -> bool {
        self.posed.between
    }

    /// How many wakes were asked for ([`DrapeScene::request_wake`]): the frame loop wakes the
    /// garment on the GPU when this moves and the revision does not.
    pub fn wakes(&self) -> u64 {
        self.wakes
    }

    /// The skin revision of the field of [`DrapeScene::field`] ([`BodyScene::skin_revision`]);
    /// `None` before the first field.
    pub fn field_skin(&self) -> Option<u32> {
        self.field_for
    }

    /// The body revision the garment of [`DrapeScene::garment`] was placed on
    /// ([`BodyScene::revision`]); `None` before the first garment.
    pub fn placed_on(&self) -> Option<u32> {
        self.garment_body
    }

    /// Sets the step of the cloth, mm (at least 5), in place of [`STEP_MM`] (D77). **For
    /// measurements only** (M4-T28: the dress at 10 mm in the browser); nothing in the product
    /// calls it and no command of the UI reaches it. Every piece is meshed again and the
    /// garment posed anew at the next update.
    pub fn set_step_mm(&mut self, mm: f64) {
        let mm = if mm.is_finite() { mm.max(5.0) } else { STEP_MM };
        #[allow(clippy::float_cmp)] // the same value set again changes nothing
        if mm == self.step_mm {
            return;
        }
        self.step_mm = mm;
        self.forget_meshes();
        self.pose = true;
    }

    /// The step of the cloth, mm: [`STEP_MM`] unless a measurement set another.
    pub fn step_mm(&self) -> f64 {
        self.step_mm
    }

    /// Every piece is meshed again at the next update, as if the scene were new, in the
    /// buffers it has (tests and benchmarks: the build from nothing without the first
    /// allocations).
    pub fn forget_meshes(&mut self) {
        for slot in &mut self.slots {
            slot.meshed = false;
        }
        self.own_for = None;
        self.built_for = None;
        self.building = None;
        self.phase = Phase::Idle;
    }

    /// What the garment is, as of the last update.
    pub fn status(&self) -> DrapeStatus {
        self.status
    }

    /// The garment packed for the GPU, while [`DrapeScene::status`] is
    /// [`DrapeStatus::Ready`]; the bytes of its buffers are [`Garment::bytes`].
    pub fn garment(&self) -> Option<&Garment> {
        (self.status == DrapeStatus::Ready).then_some(&self.garment)
    }

    /// Per vertex of [`DrapeScene::garment`], how far the nearest seam and the nearest finished
    /// edge are on the flat piece ([`crate::scene::trim`]): changes with the revision, and when
    /// a waistband is put on an edge or taken off.
    pub fn trim(&self) -> &[TrimVertex] {
        &self.trim
    }

    /// Grows whenever [`DrapeScene::trim`] changes; 0 before the first.
    pub fn trim_revision(&self) -> u64 {
        self.trim_revision
    }

    /// The waistbands of [`DrapeScene::garment`] ([`crate::scene::worn_band`]), for the renderer
    /// alone: nothing falls again for them.
    pub fn bands(&self) -> &WornBands {
        &self.bands
    }

    /// Grows whenever [`DrapeScene::bands`] change; 0 before the first.
    pub fn band_revision(&self) -> u64 {
        self.band_revision
    }

    /// The shirt collars on [`DrapeScene::garment`], for the renderer.
    pub fn collars(&self) -> &WornCollars {
        &self.collars
    }

    /// Grows whenever [`DrapeScene::collars`] changes.
    pub fn collar_revision(&self) -> u64 {
        self.collar_revision
    }

    /// The buttoned centres of [`DrapeScene::garment`] ([`crate::scene::worn_buttons`]), for
    /// the renderer alone.
    pub fn buttons(&self) -> &WornButtons {
        &self.buttons
    }

    /// Grows whenever [`DrapeScene::buttons`] change; 0 before the first.
    pub fn button_revision(&self) -> u64 {
        self.button_revision
    }

    /// The triangles that close the seams of [`DrapeScene::garment`], three of its vertices
    /// each, for the renderer alone: change with the revision only.
    pub fn closing(&self) -> &[u32] {
        &self.closing.indices
    }

    /// Per vertex of [`DrapeScene::garment`], its neighbours on the lattice of its piece
    /// ([`crate::scene::smooth`]), for the renderer alone: change with the revision only.
    pub fn around(&self) -> &[Around] {
        &self.around
    }

    /// The zips of [`DrapeScene::garment`] ([`crate::scene::worn_zip`]), for the renderer
    /// alone: a zip moved on the same garment changes these and nothing else, so nothing falls
    /// again.
    pub fn zips(&self) -> &WornZips {
        &self.zips
    }

    /// Grows whenever [`DrapeScene::zips`] change; 0 before the first.
    pub fn zip_revision(&self) -> u64 {
        self.zip_revision
    }

    /// Grows whenever the garment changes, the body or the field it was placed on changes,
    /// or its pose is asked for again: the frame loop uploads it anew, at rest where it was
    /// posed. 0 before the first garment.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The distance field of the skin the garment was placed on, while
    /// [`DrapeScene::status`] is [`DrapeStatus::Ready`]: the one the garment collides with.
    pub fn field(&self) -> Option<&SdfGrid> {
        (self.status == DrapeStatus::Ready).then_some(&self.field)
    }

    /// Grows with every new field of the skin ([`DrapeScene::field`]); 0 before the first.
    pub fn field_revision(&self) -> u64 {
        self.field_revision
    }

    /// The frame loop found the garment of `revision` at rest (D70, D81): it is
    /// [`DrapeScene::at_rest`] until the revision moves. Another revision changes nothing.
    pub fn set_at_rest(&mut self, revision: u64) {
        self.rest_for = Some(revision);
    }

    /// The garment is built and the frame loop found it at rest: nothing moves until the
    /// revision does.
    pub fn at_rest(&self) -> bool {
        self.status == DrapeStatus::Ready && self.rest_for == Some(self.revision)
    }

    /// The frame loop stopped the garment of `revision` without a rest, for `why`: blown up
    /// ([`DrapeUnavailable::Unstable`], velocities that are not numbers, D94b) or fallen off
    /// the body ([`DrapeUnavailable::FellOff`], M4-b M3). It is [`DrapeScene::lost`] until
    /// the revision moves. Another revision changes nothing.
    pub fn set_lost(&mut self, revision: u64, why: DrapeUnavailable) {
        self.lost_for = Some((revision, why));
    }

    /// Why the garment, built, was stopped by the frame loop without a rest: it is not
    /// shown, and nothing is computed on it until the revision moves ("Rimetti addosso",
    /// another garment, another body). `None` while it is not.
    pub fn lost(&self) -> Option<DrapeUnavailable> {
        match self.lost_for {
            Some((revision, why))
                if self.status == DrapeStatus::Ready && revision == self.revision =>
            {
                Some(why)
            }
            _ => None,
        }
    }

    /// A build is under way: the next updates go on with it.
    pub fn pending(&self) -> bool {
        self.phase != Phase::Idle
    }

    /// Which way the squares of the lattice of each piece are cut ([`lattice::cuts`], D188),
    /// in the order of the pieces of the seam table: read when a build starts, so from a
    /// table that is settled and never while a gesture is open.
    pub fn cuts(&self) -> &[Diagonals] {
        &self.cuts
    }

    /// What the tests count: builds finished (garment or failure), pieces meshed.
    pub fn builds(&self) -> (u64, u64) {
        (self.builds, self.meshes_made)
    }

    /// The same of the rings of the flounce: how many were meshed, again for a coarser step too.
    pub fn rings_made(&self) -> u64 {
        self.rings_made
    }

    /// How many times a piece of the table was posed: none when only the flounce changes.
    pub fn poses_made(&self) -> u64 {
        self.poses_made
    }

    /// The pairs and cords of the garment as last sewn.
    pub fn sewing(&self) -> &Sewing {
        &self.sewing
    }

    /// The loops of free border of the garment as last sewn, with the classes read from its
    /// pose (D83): the ones that have a tape are [`Garment::bands`], in this order.
    pub fn loops(&self) -> &Loops {
        &self.loops
    }

    /// The pieces of the garment as last built, in the order of its vertices: those of the table,
    /// not the rings of the flounce, which follow them.
    pub fn pieces(&self) -> impl Iterator<Item = PieceId> + '_ {
        self.slots.iter().filter_map(|s| s.id.piece())
    }

    /// The flounce the garment is worn with, as last built, and its first vertex; `None` without one.
    pub fn flounce(&self) -> Option<(&WornFlounce, u32)> {
        let first = self.sewing.piece_first.get(self.own)?;
        (self.slots.len() > self.own).then_some((&self.flounce, *first))
    }

    /// Why [`DrapeScene::garment`] is without the flounce the pattern has; `None` if it has none or
    /// is worn with it.
    pub fn flounce_left_out(&self) -> Option<FlounceLeftOut> {
        self.left_out
    }

    /// Whether the flounce of the garment worn crosses it, or itself, with the vertices `at`: where the
    /// frame loop read them back at rest. What the garment does without it is not counted. `false`
    /// without a flounce. Of the garment last built, also while another is being built.
    pub fn flounce_crosses(&mut self, at: &[[f32; 4]]) -> bool {
        let garment = &self.garment;
        if !garment.has_flounce() || at.len() != garment.vertex_count() {
            return false;
        }
        weld_classes(garment.vertex_count(), &garment.links, &mut self.weld);
        let (own, mut found) = (garment.own_triangles, false);
        crossings_each(
            at,
            &garment.indices,
            &self.weld,
            &mut self.cross_ws,
            |_, last| found |= last >= own,
        );
        found
    }

    /// The frame loop let the garment of `revision` fall and its flounce ended through the cloth, or
    /// never came to rest: the garment is posed again without it ([`FlounceLeftOut::Tangled`]). Returns
    /// whether it is: another revision than the current one, or a garment without a flounce, changes
    /// nothing.
    ///
    /// The refusal holds for what fell, the packed garment to the bit on the same field: the same bytes
    /// in the same fabric fall the same way, so an edit that leaves them (a waistband) or the pose asked
    /// for again does not let the flounce fall once more. Any other garment does, and another fabric
    /// ([`DrapeScene::forget_refusal`]).
    pub fn refuse_flounce(&mut self, revision: u64) -> bool {
        if !self.stands_with_flounce(revision) {
            return false;
        }
        self.refused.clone_from(&self.garment);
        self.refused_on = Some(self.garment_field);
        self.request_pose();
        true
    }

    /// The garment of `revision` ended badly after the hand pulled it, before its flounce was judged:
    /// posed again with the flounce, to see what it does alone. Returns whether it is, as
    /// [`DrapeScene::refuse_flounce`].
    pub fn try_flounce_again(&mut self, revision: u64) -> bool {
        let stands = self.stands_with_flounce(revision);
        if stands {
            self.request_pose();
        }
        stands
    }

    /// Whether the garment of `revision` has a flounce, is the one worn and no other is being built.
    fn stands_with_flounce(&self, revision: u64) -> bool {
        self.status == DrapeStatus::Ready
            && self.garment.has_flounce()
            && revision == self.revision
            && self.built_for.is_some()
    }

    /// The fabric changed: the flounce refused may fall another way.
    pub fn forget_refusal(&mut self) {
        self.refused_on = None;
    }

    /// Whether the garment just packed is the one whose flounce was refused.
    fn was_refused(&self) -> bool {
        self.refused_on == Some(self.field_revision) && self.next == self.refused
    }

    /// Where the time of a unit of `phase` is kept (a sink for the steps between phases).
    fn cost_of(&mut self, phase: Phase) -> &mut f64 {
        let cost = &mut self.cost;
        match phase {
            Phase::Begin => &mut cost.begin,
            Phase::Rings => &mut cost.rings,
            Phase::Stand => &mut cost.stand,
            Phase::Find => &mut cost.find,
            Phase::Ring(k) => {
                (self.slots.get_mut(self.own + k)).map_or(&mut cost.none, |s| &mut s.mesh_ms)
            }
            Phase::PlaceRing(k) => {
                (self.slots.get_mut(self.own + k)).map_or(&mut cost.none, |s| &mut s.place_ms)
            }
            Phase::Sew => &mut cost.sew,
            Phase::Pack => &mut cost.pack,
            Phase::Touch => &mut cost.touch,
            Phase::Cross => &mut cost.cross,
            Phase::Mesh(i) => self
                .slots
                .get_mut(i)
                .map_or(&mut cost.none, |s| &mut s.mesh_ms),
            Phase::Trim(i) => self
                .slots
                .get_mut(i)
                .map_or(&mut cost.none, |s| &mut s.trim_ms),
            Phase::Place(i) => self
                .slots
                .get_mut(i)
                .map_or(&mut cost.none, |s| &mut s.place_ms),
            Phase::Part(i) => self
                .slots
                .get_mut(i)
                .map_or(&mut cost.none, |s| &mut s.part_ms),
            Phase::Idle | Phase::Field => &mut cost.none,
        }
    }

    /// How long the next unit took last time, ms; NaN if it was never measured.
    fn predicted(&self) -> f64 {
        let cost = &self.cost;
        match self.phase {
            // The field goes by its own units, at least one.
            Phase::Idle | Phase::Field => 0.0,
            Phase::Begin => cost.begin,
            Phase::Rings => cost.rings,
            Phase::Stand => cost.stand,
            Phase::Find => cost.find,
            Phase::Ring(k) => self.slots.get(self.own + k).map_or(0.0, |s| s.mesh_ms),
            Phase::PlaceRing(k) => self.slots.get(self.own + k).map_or(0.0, |s| s.place_ms),
            Phase::Sew => cost.sew,
            Phase::Pack => cost.pack,
            Phase::Touch => cost.touch,
            Phase::Cross => cost.cross,
            Phase::Mesh(i) => self.slots.get(i).map_or(0.0, |s| s.mesh_ms),
            Phase::Trim(i) => self.slots.get(i).map_or(0.0, |s| s.trim_ms),
            Phase::Place(i) => self.slots.get(i).map_or(0.0, |s| s.place_ms),
            Phase::Part(i) => self.slots.get(i).map_or(0.0, |s| s.part_ms),
        }
    }

    /// What a garment already built says when it is asked for again.
    fn outcome(&self) -> DrapeStatus {
        match self.status {
            DrapeStatus::Failed(why) => DrapeStatus::Failed(why),
            _ => DrapeStatus::Ready,
        }
    }

    fn fail(&mut self, why: DrapeUnavailable, stamp: Stamp) {
        // The next garment is new anyway: there is none now.
        self.pose = false;
        self.good = false;
        self.own_for = None;
        self.phase = Phase::Idle;
        self.building = None;
        self.built_for = Some(stamp);
        self.builds += 1;
        self.status = DrapeStatus::Failed(why);
    }

    /// Units of the field of the skin, up to [`FIELD_SLICE_MS`] into the slice that began at
    /// `start` (all of them without a clock); whether the field is done. Then the phase is
    /// [`Phase::Begin`].
    fn field_slice(&mut self, input: &DrapeInput<'_>, start: Option<f64>) -> bool {
        let _span = tracing::info_span!("drape.sdf").entered();
        let body = input.body;
        let skin = body.skin_revision();
        let (positions, triangles) = (body.skin_positions(), body.topology().triangles());
        if self.field_building != Some(skin) || !self.builder.is_building() {
            self.builder.start(positions, triangles);
            self.field_building = Some(skin);
        }
        let done = match (input.clock, start) {
            (Some(now), Some(start)) => {
                let left = FIELD_SLICE_MS - (now() - start);
                self.builder.advance_within(positions, triangles, left, now)
            }
            _ => self.builder.advance(positions, triangles, u32::MAX),
        };
        if done {
            self.take_field(skin, body);
            self.phase = Phase::Begin;
        }
        done
    }

    /// The field just built goes in, for the skin of `body`, of revision `skin`.
    fn take_field(&mut self, skin: u32, body: &BodyScene) {
        let stats = *self.builder.stats();
        if stats.open_rows > 0 || stats.skipped_triangles > 0 || stats.clipped {
            // The sign of some rows, or some triangles, are missing: the garment may go
            // through the skin there. Said, not refused: the field is the best there is.
            tracing::warn!(?stats, "the field of the skin is not whole");
        }
        self.builder.take(&mut self.field);
        // 0.1 ms, 0.2 at most (sizes 38 to 54, native): no unit of its own, the slice has a
        // millisecond left over ([`FIELD_SLICE_MS`]).
        blunt_breasts(&mut self.field, body);
        self.field_for = Some(skin);
        self.field_building = None;
        self.field_revision += 1;
    }

    /// One unit of work; the phase moves on.
    fn unit(&mut self, input: &DrapeInput<'_>) -> Result<(), DrapeUnavailable> {
        match self.phase {
            // The field is done by `field_slice`, before any unit.
            Phase::Idle | Phase::Field => {}
            Phase::Begin => {
                self.drop_rings();
                self.leaving_out = None;
                self.phase = if self.own_stands(input) {
                    // The flounce alone changed, or the pose is asked for again.
                    Phase::Rings
                } else {
                    self.own_for = None;
                    self.begin(input.pattern)?;
                    Phase::Mesh(0)
                };
            }
            Phase::Mesh(i) => {
                if i < self.own {
                    self.mesh(input.pattern, i)?;
                    self.phase = Phase::Mesh(i + 1);
                } else {
                    self.phase = Phase::Rings;
                }
            }
            Phase::Sew => {
                self.sew(input.pattern)?;
                self.phase = Phase::Trim(0);
            }
            Phase::Trim(i) => {
                if i < self.slots.len() {
                    self.trim_piece(input.pattern, i);

                    self.phase = Phase::Trim(i + 1);
                } else {
                    self.close_seams();
                    self.phase = Phase::Place(0);
                }
            }
            Phase::Place(i) => {
                if i < self.own && !self.own_stands(input) {
                    self.poses_made += 1;
                    self.place(input, i)?;
                    self.phase = Phase::Part(i);
                } else {
                    self.own_for = Some(self.own_key(input));
                    self.phase = if self.slots.len() > self.own {
                        Phase::Stand
                    } else {
                        Phase::Find
                    };
                }
            }
            Phase::Rings | Phase::Ring(_) | Phase::Stand | Phase::PlaceRing(_) => {
                self.phase = self.flounce_unit(input.pattern);
            }
            Phase::Find => {
                self.find_zips(input.pattern);
                self.find_bands(input.pattern);
                self.lay_collars(input.pattern);
                self.find_buttons(input.pattern);
                self.phase = Phase::Pack;
            }
            Phase::Part(i) => {
                self.part(input, i)?;
                self.phase = Phase::Place(i + 1);
            }
            Phase::Pack => {
                self.pack()?;
                self.phase = if DRAPE_TOUCH {
                    Phase::Touch
                } else {
                    Phase::Cross
                };
            }
            Phase::Touch => {
                self.touch();
                self.phase = Phase::Cross;
            }
            Phase::Cross => {
                if self.next.has_flounce() && self.was_refused() {
                    self.phase = self.leave_out(FlounceLeftOut::Tangled);
                } else if self.cross() {
                    self.finish(input.body.revision());
                    self.phase = Phase::Idle;
                } else if self.flounce.other_pose() {
                    self.phase = Phase::Stand;
                } else {
                    self.phase = self.leave_out(FlounceLeftOut::Crossing);
                }
            }
        }
        Ok(())
    }

    /// The pieces in the order of the seams, what the outlines do not say of them, and the
    /// counts of their stretches.
    fn begin(&mut self, pattern: &PatternScene) -> Result<(), DrapeUnavailable> {
        let view = pattern.view();
        // Every slot to the spares; each piece takes its own back.
        self.spare.append(&mut self.slots);
        for id in pattern.seam_pieces() {
            let mut slot = self.take_slot(SlotId::Piece(id));
            let piece = view.pieces.iter().find(|p| p.id == id);
            slot.copy = piece.is_some_and(|p| p.copies == Copies::MirroredPair);
            if let Some(piece) = piece {
                slot.gather
                    .extend(piece.edges.iter().map(|e| match (e.kind, e.gather) {
                        (PatternEdgeKind::Free, Some(g)) => g.from_mm / g.to_mm,
                        _ => 1.0,
                    }));
            }
            // The elastic in a hem holds it as long as the arm or the leg, whatever it is opened by.
            for on in view.elastic_edges.iter().filter(|e| e.piece == id) {
                let own = view.elastics.get(on.band as usize);
                let own = own.filter(|e| e.at != ElasticAt::Waist);
                if let (Some(own), Some(ratio)) = (own, slot.gather.get_mut(on.edge as usize)) {
                    *ratio = own.ratio.max(1.0);
                }
            }
            if let Some(kinds) = pattern.centre_kinds(id) {
                slot.centre.extend_from_slice(kinds);
            }
            self.slots.push(slot);
        }
        if self.slots.is_empty() {
            return Err(DrapeUnavailable::NoPieces);
        }
        // A piece on the table left out of the seams has no mesh to cut from.
        if self.slots.len() != view.pieces.len() {
            return Err(DrapeUnavailable::NotSewn);
        }
        self.own = self.slots.len();
        let list = sew_list(&mut self.sew_list, &self.slots, pattern)?;
        edge_counts(
            &list,
            &pattern.seams().seams,
            self.step_mm,
            &mut self.counts,
        );
        lattice::cuts(
            |i| list.get(i).map(|piece| piece.outline),
            list.len(),
            &pattern.seams().seams,
            &mut self.cuts,
        );
        self.sew_list = recycle_sew(list);
        for (slot, &cut) in self.slots.iter_mut().zip(&self.cuts) {
            slot.diagonals = cut;
        }
        Ok(())
    }

    /// A slot for `id`: the one it had, another that is spare, or a new one.
    fn take_slot(&mut self, id: SlotId) -> Slot {
        let mut slot = match self.spare.iter().position(|s| s.id == id) {
            Some(i) => self.spare.swap_remove(i),
            None => self.spare.pop().map_or_else(
                || Slot::new(id),
                |mut s| {
                    s.reuse(id);
                    s
                },
            ),
        };
        slot.reuse_inputs(id);
        slot
    }

    /// What the pieces of the table are meshed and posed for, now.
    fn own_key(&self, input: &DrapeInput<'_>) -> (u32, u32, u64) {
        let view = input.pattern.garment_revision();
        (view, input.body.revision(), self.field_revision)
    }

    /// Whether the pieces of the table are meshed and posed for what they are now.
    fn own_stands(&self, input: &DrapeInput<'_>) -> bool {
        self.own_for == Some(self.own_key(input))
    }

    /// The unit of work of [`DrapeScene::unit`] when it is one of the flounce's; what comes next.
    fn flounce_unit(&mut self, pattern: &PatternScene) -> Phase {
        let phase = self.phase;
        let next = match phase {
            Phase::Rings => {
                (self.rings(pattern)).map(|some| if some { Phase::Ring(0) } else { Phase::Sew })
            }
            Phase::Ring(k) => self.ring(k),
            Phase::PlaceRing(k) if self.own + k == self.slots.len() => Ok(Phase::Find),
            Phase::PlaceRing(k) if self.place_ring(k) => Ok(Phase::PlaceRing(k + 1)),
            Phase::PlaceRing(_) => Err(FlounceLeftOut::NotMeshed),
            Phase::Stand => {
                self.stand();
                Ok(Phase::PlaceRing(0))
            }
            other => Ok(other),
        };
        next.unwrap_or_else(|why| self.leave_out(why))
    }

    /// The rings of the flounce to the spares.
    fn drop_rings(&mut self) {
        let own = self.own.min(self.slots.len());
        // For the pieces too, which go there when they are meshed again.
        self.spare.reserve(self.slots.len());
        self.spare.extend(self.slots.drain(own..));
        self.flounce.clear();
    }

    /// The garment goes on without its flounce, for `why`: sewn again if it was sewn with it.
    fn leave_out(&mut self, why: FlounceLeftOut) -> Phase {
        tracing::info!(?why, "the garment is worn without its flounce");
        self.drop_rings();
        self.leaving_out = Some(why);
        Phase::Sew
    }

    /// A slot for every ring of the flounce of the pattern, after the pieces; `false` if there is
    /// none.
    fn rings(&mut self, pattern: &PatternScene) -> Result<bool, FlounceLeftOut> {
        let Some(held) = pattern.flounces().held() else {
            return Ok(false);
        };
        let own = self.slots[..self.own].iter();
        let vertices = own.map(|s| s.mesh.rest.len() * (1 + usize::from(s.copy)));
        let garment = (self.own, vertices.sum());
        let counts = &self.counts;
        let hosts = held.host.iter();
        let hem = WornFlounce::hangs_from(hosts.filter_map(|host| {
            let slot = self.slots.get(host.piece as usize)?;
            Some((&slot.mesh_outline, host.edge as usize))
        }));
        (self.flounce).lay(held, garment, hem, self.step_mm, |piece, edge| {
            counts.of(piece as usize).get(edge as usize).copied()
        })?;
        for k in 0..self.flounce.count() {
            let mut slot = self.take_slot(SlotId::Flounce(small(k)));
            slot.copy = self.flounce.pair();
            slot.diagonals = PLAIN_DIAGONALS;
            self.slots.push(slot);
        }
        Ok(true)
    }

    /// Ring `k` of the flounce meshed, and what comes next.
    fn ring(&mut self, k: usize) -> Result<Phase, FlounceLeftOut> {
        if self.own + k >= self.slots.len() {
            let rings = &self.slots[self.own..];
            let vertices = rings.iter().map(|s| s.mesh.rest.len()).sum();
            let again = self.flounce.too_many(vertices)?;
            return Ok(if again { Phase::Ring(0) } else { Phase::Sew });
        }
        let (before, slots) = self.slots.split_at_mut(self.own + k);
        let slot = &mut slots[0];
        slot.meshed = false;
        self.flounce.rings().outline(k, &mut slot.mesh_outline);
        self.rings_made += 1;
        // Both sides of the body alike (`mou_sim::even`): edge 0 is the image of the last of the
        // stretches, which come before the two cuts and the outer edge.
        let counts = self.flounce.counts(k);
        let first = counts.len().saturating_sub(4);
        let facing = self.flounce.facing(k);
        let other = facing.and_then(|f| Some((before.get(self.own + f)?, self.flounce.counts(f))));
        let other = other.map(|(o, counts)| (o, (&o.mesh_outline, counts)));
        if let Some((other, _)) =
            other.filter(|(_, other)| faces(*other, (&slot.mesh_outline, counts), first))
        {
            write_image(&other.mesh, &other.mesh_outline, first, &mut slot.mesh);
        } else {
            let input = MeshInput {
                piece: &slot.mesh_outline,
                counts,
                centre: &[],
                // The outline of a ring hangs with its grain upright.
                grain: GRAIN_UP,
                step_mm: self.flounce.step_mm(),
                diagonals: slot.diagonals,
            };
            let (ws, out) = (&mut self.mesh_ws, &mut slot.mesh);
            let mut even = Ok(false);
            if facing == Some(k) {
                even = mesh_even(&input, first, ws, &mut self.even_ws, out);
            }
            let made = match even {
                Ok(true) => Ok(()),
                _ => mesh_piece(&input, ws, out),
            };
            if let Err(err) = made {
                tracing::warn!(ring = k, %err, "a ring of the flounce cannot be meshed");
                return Err(FlounceLeftOut::NotMeshed);
            }
        }
        if slot.copy {
            slot.mesh.write_mirrored(&mut slot.copy_mesh);
        } else {
            slot.copy_mesh.clear();
        }
        Ok(Phase::Ring(k + 1))
    }

    /// The line of the flounce on the pieces as posed.
    fn stand(&mut self) {
        let slots = &self.slots[..self.own];
        self.flounce.stand(|k| {
            let slot = slots.get(k)?;
            Some(HostPiece {
                mesh: &slot.mesh,
                posed: &slot.placed,
                copy: slot.copy.then_some(&slot.copy_placed),
            })
        });
    }

    /// Ring `k` of the flounce placed; whether it could be.
    fn place_ring(&mut self, k: usize) -> bool {
        let slot = &mut self.slots[self.own + k];
        match (self.flounce).place(k, &slot.mesh, &self.field, &mut slot.placed) {
            Ok(stats) => slot.clear = stats.crossed == 0,
            Err(err) => {
                tracing::warn!(ring = k, %err, "a ring of the flounce cannot be placed");
                return false;
            }
        }
        if slot.copy {
            slot.placed.write_mirrored(&mut slot.copy_placed);
        } else {
            slot.copy_placed.clear();
        }
        true
    }

    /// Piece `i` meshed, unless what it is meshed from is what it was.
    fn mesh(&mut self, pattern: &PatternScene, i: usize) -> Result<(), DrapeUnavailable> {
        let counts = self.counts.of(i);
        let step_mm = self.step_mm;
        let slot = &mut self.slots[i];
        let id = slot.id.piece().ok_or(DrapeUnavailable::NotSewn)?;
        let outline = pattern.opened(id).ok_or(DrapeUnavailable::NotSewn)?;
        let same = slot.meshed
            && same_outline(&slot.mesh_outline, outline)
            && slot.mesh_counts == counts
            && slot.mesh_centre == slot.centre
            && slot.mesh_diagonals == slot.diagonals;
        if !same {
            slot.meshed = false;
            let input = MeshInput {
                piece: outline,
                counts,
                centre: &slot.centre,
                grain: GRAIN_UP,
                step_mm,
                diagonals: slot.diagonals,
            };
            self.meshes_made += 1;
            if let Err(err) = mesh_piece(&input, &mut self.mesh_ws, &mut slot.mesh) {
                tracing::warn!(piece = id.0, %err, "a piece of the garment cannot be meshed");
                // The border is what the user can mend; the rest is not in the drawing.
                return Err(match err {
                    MeshError::Uneven { .. } | MeshError::Crossing { .. } => {
                        DrapeUnavailable::NotMeshed
                    }
                    _ => DrapeUnavailable::NotBuilt,
                });
            }
            copy_piece(outline, &mut slot.mesh_outline);
            slot.mesh_counts.clear();
            slot.mesh_counts.extend_from_slice(counts);
            slot.mesh_centre.clone_from(&slot.centre);
            slot.mesh_diagonals = slot.diagonals;
            slot.meshed = true;
        }
        if slot.copy {
            slot.mesh.write_mirrored(&mut slot.copy_mesh);
        } else {
            slot.copy_mesh.clear();
        }
        Ok(())
    }

    /// The pairs and the cords; every seam sewn, every side with its other.
    fn sew(&mut self, pattern: &PatternScene) -> Result<(), DrapeUnavailable> {
        let list = sew_list(&mut self.sew_list, &self.slots, pattern)?;
        let seams = &pattern.seams().seams;
        sew_attached(
            &list,
            &self.slots,
            seams,
            self.flounce.attached(),
            &mut self.sewing,
        );
        let mesh = |i: usize| self.slots.get(i).map(|s| &s.mesh);
        self.slits
            .cut(pattern.slits(), pattern.seams(), mesh, &mut self.sewing);
        // The borders of the garment, that with the flounce on it too: it hangs from them as before.
        let own = self.own;
        loops(
            &list[..own],
            &self.slots[..own],
            &self.sewing,
            &mut self.loops,
        );
        self.sew_list = recycle_sew(list);
        if !self.sewing.unsewn.is_empty() || self.sewing.unpaired > 0 {
            tracing::warn!(
                unsewn = self.sewing.unsewn.len(),
                unpaired = self.sewing.unpaired,
                "a seam of the garment cannot be sewn"
            );
            return Err(DrapeUnavailable::NotSewn);
        }
        Ok(())
    }

    /// How far the vertices of piece `i` are from its seams and its finished edges.
    fn trim_piece(&mut self, pattern: &PatternScene, i: usize) {
        let slot = &mut self.slots[i];
        slot.sewn.clear();
        if let SlotId::Flounce(k) = slot.id {
            self.flounce.trim(k as usize, &mut slot.sewn);
        }
        slot.sewn.resize(slot.mesh.edges as usize, Sewn::No);
        for seam in &pattern.seams().seams {
            let what = if seam.kind == SeamKind::Dart {
                Sewn::Dart
            } else {
                Sewn::Seam
            };
            for side in seam.sides.iter().filter(|s| s.piece as usize == i) {
                if let Some(sewn) = slot.sewn.get_mut(side.edge as usize) {
                    *sewn = what;
                }
            }
        }
        for band in pattern.bands().held() {
            for (_, edge) in band.sewn_edges().filter(|&(p, _)| p as usize == i) {
                if let Some(sewn) = slot.sewn.get_mut(edge as usize) {
                    *sewn = Sewn::Band;
                }
            }
        }
        slot.band_stiff.clear();
        #[allow(clippy::cast_possible_truncation)] // a step of the lattice, mm
        let step = self.step_mm as f32;
        // The stand and the cuff are interfaced: what is sewn into them bends as a lap does.
        let collars = pattern.collars().held().flat_map(GarmentCollar::sewn_edges);
        let cuffs = pattern.bands().held_cuffs();
        let cuffs = cuffs.flat_map(|c| c.band.sewn_edges());
        for (_, edge) in collars.chain(cuffs).filter(|&(p, _)| p as usize == i) {
            let Some(sewn) = slot.sewn.get_mut(edge as usize) else {
                continue;
            };
            *sewn = Sewn::Band;
            slot.band_stiff.resize(slot.mesh.rest.len(), 1.0);
            let line = slot.mesh.edge(edge as usize);
            let strip = (LAP_TIMES, SEAM_MM);
            stiffen_beside(&slot.mesh, line, strip, step, &mut slot.band_stiff);
        }
        for edge in self.flounce.borders(i) {
            if let Some(sewn) = slot.sewn.get_mut(edge as usize) {
                *sewn = Sewn::Seam;
            }
        }
        for lap in pattern.laps().held().filter(|l| l.piece as usize == i) {
            if let Some(sewn) = slot.sewn.get_mut(lap.edge as usize) {
                *sewn = Sewn::Lap;
            }
        }
        let slits = &mut self.slits;
        self.trim_work.write_open(
            &slot.mesh,
            &slot.centre,
            &slot.sewn,
            slits.on_piece(i, false),
            &mut slot.trim,
        );
        slot.trim_traced.clear();
        slot.slit_stiff.iter_mut().for_each(Vec::clear);
        if slits.on_piece(i, true).is_empty() {
            return;
        }
        for (traced, out) in [true, false].into_iter().zip(&mut slot.slit_stiff) {
            stiffness_beside(&slot.mesh, slits.on_piece(i, traced), step, out);
        }
        self.trim_work.write_open(
            &slot.mesh,
            &slot.centre,
            &slot.sewn,
            slits.on_piece(i, true),
            &mut slot.trim_traced,
        );
    }

    /// The triangles between the two sides of every seam, for the renderer.
    fn close_seams(&mut self) {
        self.next_closing.start();
        for (i, slot) in self.slots.iter().enumerate() {
            let copy = slot.copy.then(|| self.sewing.copy_first[i]);
            let first = self.sewing.piece_first[i];
            self.next_closing
                .piece(&slot.mesh, &slot.centre, &slot.sewn, first, copy);
        }
        self.next_closing.close(self.sewing.pair_links());
    }

    /// Where the zips are on the garment as sewn and placed, for the renderer; and with a fly,
    /// that covers one of them, for how stiff it is.
    fn find_zips(&mut self, pattern: &PatternScene) {
        let (slots, sewing) = (&self.slots, &self.sewing);
        let vertices = slots
            .iter()
            .map(|s| s.placed.positions.len() + s.copy_placed.positions.len())
            .sum();
        let found = || pattern.openings().iter().map(|o| (o.run, o.open_mm));
        let piece = |k: usize| {
            let slot = slots.get(k)?;
            Some(ZipPiece {
                mesh: &slot.mesh,
                first: *sewing.piece_first.get(k)?,
                copy: slot.copy.then(|| sewing.copy_first[k]),
                posed: &slot.placed.positions,
            })
        };
        let (closures, seams, flies) = (pattern.closures(), pattern.seams(), pattern.flies());
        let covered = |i| flies.held().any(|f| f.closure == i);
        let (work, next) = (&mut self.zip_work, &mut self.next_zips);
        work.write((closures, covered), found(), seams, piece, vertices, next);
        self.all_zips.vertices.clear();
        self.all_zips.parts.clear();
        if flies.held().next().is_some() {
            let all = &mut self.all_zips;
            work.write((closures, |_| false), found(), seams, piece, vertices, all);
        }
    }

    /// Where the waistbands are sewn to the garment, for the renderer.
    fn find_bands(&mut self, pattern: &PatternScene) {
        let (slots, sewing) = (&self.slots, &self.sewing);
        let laps = pattern.laps().held();
        self.next_bands.write(pattern.bands(), |k| {
            let slot = slots.get(k)?;
            Some(BandedPiece {
                mesh: &slot.mesh,
                first: *sewing.piece_first.get(k)?,
                copy: slot.copy.then(|| sewing.copy_first[k]),
                front: laps
                    .clone()
                    .any(|l| l.piece as usize == k && l.side == CentreSide::Front),
            })
        });
    }

    /// The shirt collars on the garment as sewn, for the renderer.
    fn lay_collars(&mut self, pattern: &PatternScene) {
        let (slots, sewing) = (&self.slots, &self.sewing);
        let held = || pattern.collars().held();
        self.collar_falls.clear();
        self.collar_falls.extend(held().map(|c| c.fall_mm));
        self.collar_work.write(
            held().map(GarmentCollar::on),
            |k| {
                let slot = slots.get(k)?;
                Some(BandedPiece {
                    mesh: &slot.mesh,
                    first: *sewing.piece_first.get(k)?,
                    copy: slot.copy.then(|| sewing.copy_first[k]),
                    front: false,
                })
            },
            &mut self.next_collars,
        );
    }

    /// The collars just laid are those of the garment.
    fn take_collars(&mut self) {
        if self.next_collars != self.collars {
            std::mem::swap(&mut self.collars, &mut self.next_collars);
            self.collar_revision += 1;
        }
    }

    /// The buttons, the buttonholes, the laps and the topstitching of the fly on the garment, for
    /// the renderer; and how stiff the laps are.
    fn find_buttons(&mut self, pattern: &PatternScene) {
        let (slots, sewing) = (&self.slots, &self.sewing);
        let vertices = slots
            .iter()
            .map(|s| s.placed.positions.len() + s.copy_placed.positions.len())
            .sum();
        #[allow(clippy::cast_possible_truncation)] // a step of the lattice, mm
        let step_mm = self.step_mm as f32;
        self.button_work.write(
            pattern.laps().held(),
            pattern.flies().held(),
            |k| {
                let slot = slots.get(k)?;
                Some(ButtonedPiece {
                    mesh: &slot.mesh,
                    piece: slot.id.number(),
                    first: *sewing.piece_first.get(k)?,
                    copy: slot.copy.then(|| sewing.copy_first[k]),
                    posed: &slot.placed.positions,
                })
            },
            (vertices, step_mm),
            &mut self.next_buttons,
            &mut self.lap_stiff,
        );
    }

    /// Piece `i` placed where it was cut from, on the field of the skin. Its copy waits
    /// for [`DrapeScene::part`].
    fn place(&mut self, input: &DrapeInput<'_>, i: usize) -> Result<(), DrapeUnavailable> {
        let (pattern, body) = (input.pattern, input.body);
        let slot = &mut self.slots[i];
        let missing = DrapeUnavailable::NotSewn;
        let id = slot.id.piece().ok_or(missing)?;
        let piece = pattern.mesh(id).ok_or(missing)?;
        // On the surface of its garment: the working surface, but for garments apart.
        let garment = pattern.garment(id);
        let (on_pos, on_nrm) = (body.positions_of(garment), body.normals_of(garment));
        piece.positions(body.topology(), on_pos, &mut self.on_pos);
        // The normals are interpolated as the positions are.
        piece.positions(body.topology(), on_nrm, &mut self.on_nrm);
        let place = PlaceInput {
            mesh: &slot.mesh,
            outline: pattern.opened(id).ok_or(missing)?,
            base: pattern.outline(id).ok_or(missing)?,
            piece,
            flat: pattern.flat(id).ok_or(missing)?,
            positions: &self.on_pos,
            normals: &self.on_nrm,
            offset_mm: OFFSET_MM,
        };
        match place_piece_on(&place, &self.field, &mut self.place_ws, &mut slot.placed) {
            Ok(stats) if stats.blocked > 0 => {
                tracing::debug!(
                    piece = id.0,
                    blocked = stats.blocked,
                    "steps of a hung hem with no way out of the skin: hung straight down"
                );
            }
            Ok(_) => {}
            Err(err) => {
                tracing::warn!(piece = id.0, %err, "a piece of the garment cannot be placed");
                return Err(DrapeUnavailable::NotPlaced);
            }
        }
        Ok(())
    }

    /// Piece `i`, placed by the unit before this one, taken out of itself, and its copy
    /// mirrored. The workspace and the two buffers of the surface are still those of the
    /// piece: nothing is placed between the two units.
    fn part(&mut self, input: &DrapeInput<'_>, i: usize) -> Result<(), DrapeUnavailable> {
        let pattern = input.pattern;
        let slot = &mut self.slots[i];
        let missing = DrapeUnavailable::NotSewn;
        let id = slot.id.piece().ok_or(missing)?;
        let place = PlaceInput {
            mesh: &slot.mesh,
            outline: pattern.opened(id).ok_or(missing)?,
            base: pattern.outline(id).ok_or(missing)?,
            piece: pattern.mesh(id).ok_or(missing)?,
            flat: pattern.flat(id).ok_or(missing)?,
            positions: &self.on_pos,
            normals: &self.on_nrm,
            offset_mm: OFFSET_MM,
        };
        let parted = part_piece(
            &place,
            Some(&self.field),
            &mut self.place_ws,
            &mut slot.placed,
        );
        slot.clear = parted.clear;
        if parted.before > 0 {
            tracing::debug!(
                piece = id.0,
                before = parted.before,
                left = parted.left,
                moved = parted.moved,
                "a piece posed across itself, set off by less there"
            );
        }
        if slot.copy {
            slot.placed.write_mirrored(&mut slot.copy_placed);
        } else {
            slot.copy_placed.clear();
        }
        Ok(())
    }

    /// The garment packed in `next`, the seams starting from the pose.
    #[allow(clippy::too_many_lines)]
    fn pack(&mut self) -> Result<(), DrapeUnavailable> {
        self.positions.clear();
        self.metric0.clear();
        self.next_trim.clear();
        for slot in &self.slots {
            slot.push_trim(false, &mut self.next_trim);
            self.positions.extend_from_slice(&slot.placed.positions);
            self.metric0.extend_from_slice(&slot.placed.metric0);
            if slot.copy {
                slot.push_trim(true, &mut self.next_trim);
                self.positions
                    .extend_from_slice(&slot.copy_placed.positions);
                self.metric0.extend_from_slice(&slot.copy_placed.metric0);
            }
        }
        self.slits.part(&mut self.positions);
        self.start.clear();
        self.start.extend(
            self.positions
                .iter()
                .map(|&[x, y, z]| Vec4::new(x, y, z, 0.0)),
        );
        self.sewing.set_start(&self.start);
        // Which loops the garment hangs from is read where it starts (D83).
        self.loops.classify(&self.positions);
        if self.loops.open_chains > 0 {
            tracing::debug!(
                chains = self.loops.open_chains,
                segments = self.loops.open_edges,
                "free border of the garment on no closed loop: no tape there"
            );
        }

        let mut list = recycle_pack(std::mem::take(&mut self.pack_list));
        for slot in &self.slots {
            list.push(PackPiece {
                mesh: &slot.mesh,
                piece: slot.id.number(),
            });
            if slot.copy {
                list.push(PackPiece {
                    mesh: &slot.copy_mesh,
                    piece: slot.id.number(),
                });
            }
        }
        let input = PackInput {
            pieces: &list,
            positions: Positions::Xyz(&self.positions),
            metric0: Metric::F32(&self.metric0),
            links: &self.sewing.links,
            tri_order: DRAPE_TRI_ORDER,
            tri_rounds: DRAPE_TRI_ROUNDS,
        };
        let packed = if DRAPE_STIFF {
            // The zip only beside its length, not where the seam goes on sewn.
            let zips = &stiff_zips(&self.next_zips, &self.all_zips).vertices;
            #[allow(clippy::cast_possible_truncation)] // a step of the lattice, mm
            let step = self.step_mm as f32;
            self.stiff.clear();
            self.stiff
                .extend(self.next_trim.iter().enumerate().map(|(v, trim)| {
                    let zip = zips.get(v).map_or(0.0, |z| {
                        if z[1] >= 0.0 && z[2] >= 0.0 {
                            z[0]
                        } else {
                            0.0
                        }
                    });
                    stiffness(trim, zip, step)
                }));
            for (own, &lap) in self.stiff.iter_mut().zip(&self.lap_stiff) {
                *own = own.max(lap);
            }
            if !self.slits.is_empty() {
                let mut first = 0;
                for slot in &self.slots {
                    for copy in [false, true].into_iter().take(1 + usize::from(slot.copy)) {
                        let own = &mut self.stiff[first..first + slot.mesh.rest.len()];
                        slot.stiffen(copy, own);
                        first += slot.mesh.rest.len();
                    }
                }
            }
            let mut first = 0;
            for slot in &self.slots {
                let n = slot.mesh.rest.len();
                for _ in 0..=usize::from(slot.copy) {
                    let own = self.stiff[first..first + n].iter_mut();
                    own.zip(&slot.band_stiff).for_each(|(s, &b)| *s = s.max(b));
                    first += n;
                }
            }
            let flounce = self
                .sewing
                .piece_first
                .get(self.own)
                .map(|&first| Flounced {
                    first,
                    in_seam: self.flounce.in_seam(),
                });
            pack_flounced(
                &input,
                &self.loops,
                &self.stiff,
                flounce,
                &mut self.pack_ws,
                &mut self.next,
            )
        } else {
            pack_taped(&input, &self.loops, &mut self.pack_ws, &mut self.next)
        };
        self.pack_list = recycle_pack(list);
        if let Err(err) = packed {
            tracing::warn!(%err, "the garment cannot be packed");
            return Err(DrapeUnavailable::NotBuilt);
        }
        #[allow(clippy::cast_possible_truncation)] // a step of the lattice, mm
        let step = self.step_mm as f32;
        self.around_work
            .write(&self.next, step, &mut self.next_around);
        Ok(())
    }

    /// The lists of the contact added to the garment just packed. Without lists (too many
    /// entries for a `u32`) it falls without the contact.
    fn touch(&mut self) {
        if let Err(err) = pack_touch(&mut self.pack_ws, &mut self.next) {
            tracing::warn!(%err, "the garment falls without the contact of cloth on cloth");
        }
    }

    /// Whether the garment just packed crosses itself at its pose
    /// ([`DrapeScene::pose_crosses`]); `false` if its flounce does, or crosses the garment: then it is
    /// not worn.
    ///
    /// Every piece was counted on its own when it was taken out of itself, so when all are
    /// clear the garment is counted between its pieces only ([`DrapeScene::groups`]): the
    /// same answer in about half the time (the dress: 0.5 ms for 0.8 and more).
    fn cross(&mut self) -> bool {
        let garment = &self.next;
        weld_classes(garment.vertex_count(), &garment.links, &mut self.weld);
        let at = &garment.positions;
        let between = Self::groups(&self.slots, garment, &mut self.groups);
        let found = if between {
            crossings_apart(
                at,
                &garment.indices,
                &self.weld,
                &self.groups,
                &mut self.cross_ws,
            )
        } else {
            crossings(at, &garment.indices, &self.weld, &mut self.cross_ws)
        };
        if found.pairs > 0 {
            tracing::debug!(pairs = found.pairs, "the garment is posed across itself");
            // Every piece and every copy is a part.
            let parts = self.slots[..self.own].iter();
            let parts: usize = parts.map(|s| 1 + usize::from(s.copy)).sum();
            let flounce = garment.triangle_base.get(parts).copied();
            let flounce = flounce.filter(|_| self.slots.len() > self.own);
            if let Some(first) = flounce {
                let mut of_flounce = false;
                let (weld, work) = (&self.weld, &mut self.cross_ws);
                crossings_each(at, &garment.indices, weld, work, |_, last| {
                    of_flounce |= last >= first;
                });
                if of_flounce {
                    return false;
                }
            }
        }
        self.posed = PoseCount {
            crosses: found.pairs > 0,
            between,
        };
        true
    }

    /// The group of every triangle of `garment` for the count between its pieces
    /// ([`crossings_apart`]), in `out`; `false` if every pair must be compared.
    ///
    /// Two triangles of one piece, or of one copy, need not be compared again when the piece
    /// is clear ([`mou_sim::place::Parted::clear`]: no two of its triangles without a common vertex cross
    /// where it was posed, and two with a common vertex are never counted) and both are
    /// still where the piece was posed. That is checked here, bit by bit, and not assumed:
    ///
    /// - a triangle with a vertex that is not where its piece was posed (the lips of a
    ///   slit are moved apart after the pose) goes in the group [`EVERY`], and is compared
    ///   with every other;
    /// - a copy is the mirror image of its piece, vertex by vertex and triangle by triangle:
    ///   `x` negated is exact, and it turns every `orient3d` of the count into its opposite,
    ///   which changes no answer of [`mou_sim::cross`];
    /// - a part of the garment that is not the triangles of its piece, or a piece that is
    ///   not clear, and every pair is compared as before.
    fn groups(slots: &[Slot], garment: &Garment, out: &mut Vec<u32>) -> bool {
        out.clear();
        if !slots.iter().all(|s| s.clear) {
            return false;
        }
        let bits = |p: [f32; 3]| p.map(f32::to_bits);
        let mut part = 0_usize;
        for slot in slots {
            for copy in [false, true] {
                if copy && !slot.copy {
                    continue;
                }
                let (Some(&v0), Some(&t0)) = (
                    garment.vertex_base.get(part),
                    garment.triangle_base.get(part),
                ) else {
                    return false;
                };
                let Ok(group) = u32::try_from(part) else {
                    return false;
                };
                let (first, posed) = (t0 as usize, &slot.placed.positions);
                let mesh = if copy { &slot.copy_mesh } else { &slot.mesh };
                let own = &slot.mesh.triangles;
                let (Some(at), Some(corners)) = (
                    garment
                        .positions
                        .get(v0 as usize..v0 as usize + posed.len()),
                    garment.indices.get(3 * first..3 * (first + own.len())),
                ) else {
                    return false;
                };
                if mesh.triangles.len() != own.len() {
                    return false;
                }
                for (tri, own) in corners.as_chunks::<3>().0.iter().zip(own) {
                    // The triangle of the piece: of the copy, with its corners turned.
                    let mut here = tri.map(|v| v.wrapping_sub(v0));
                    let mut there = *own;
                    here.sort_unstable();
                    there.sort_unstable();
                    if here != there || there[2] as usize >= posed.len() {
                        return false;
                    }
                    let stays = there.iter().all(|&v| {
                        let [x, y, z] = posed[v as usize];
                        let [gx, gy, gz, _] = at[v as usize];
                        bits([if copy { -x } else { x }, y, z]) == bits([gx, gy, gz])
                    });
                    out.push(if stays { group } else { EVERY });
                }
                part += 1;
            }
        }
        out.len() == garment.indices.len() / 3
    }

    /// The garment just packed goes in: a new revision if it is not the one there was, if it
    /// was placed on another body or another field, or if the pose was asked for. `body` is
    /// the revision of the body it was placed on.
    fn finish(&mut self, body: u32) {
        self.builds += 1;
        self.left_out = self.leaving_out;
        let elsewhere =
            self.garment_field != self.field_revision || self.garment_body != Some(body);
        // `status` is `Preparing` here, whatever came before: whether there was a garment is
        // `good` (M4-b M1).
        if self.pose || elsewhere || !self.good {
            self.take_next(body);
        } else if self.next != self.garment {
            if self.next.same_but_stiffness(&self.garment) {
                // Only the hinges are stiffer or softer (a zip moved): the same garment
                // where it is, which must move again.
                std::mem::swap(&mut self.garment, &mut self.next);
                self.stiff_revision += 1;
                self.request_wake();
            } else {
                self.take_next(body);
            }
        }
        self.pose = false;
        if self.next_trim != self.trim {
            // The same garment, an edge of it with a waistband or without.
            std::mem::swap(&mut self.trim, &mut self.next_trim);
            self.trim_revision += 1;
        }
        if self.next_bands != self.bands {
            std::mem::swap(&mut self.bands, &mut self.next_bands);
            self.band_revision += 1;
        }
        self.take_collars();
        if self.next_buttons != self.buttons {
            std::mem::swap(&mut self.buttons, &mut self.next_buttons);
            self.button_revision += 1;
        }
        if self.next_zips != self.zips {
            std::mem::swap(&mut self.zips, &mut self.next_zips);
            self.zip_revision += 1;
        }
    }
}

/// The zips the garment is stiff beside: those drawn, or with a fly `all` of them.
fn stiff_zips<'a>(drawn: &'a WornZips, all: &'a WornZips) -> &'a WornZips {
    if all.vertices.is_empty() { drawn } else { all }
}

impl DrapeScene {
    /// The garment just packed is the garment, with a new revision: it is posed again.
    fn take_next(&mut self, body: u32) {
        std::mem::swap(&mut self.garment, &mut self.next);
        std::mem::swap(&mut self.closing, &mut self.next_closing);
        std::mem::swap(&mut self.around, &mut self.next_around);
        self.revision += 1;
        self.garment_field = self.field_revision;
        self.garment_body = Some(body);
    }
}

impl Slot {
    /// Whether vertex `v` of the piece, or of its copy, is on the traced side of the body.
    fn traced(&self, copy: bool, v: usize) -> bool {
        (v < self.mesh.mirrored_from as usize) != copy
    }

    /// The trim of the piece, or of its copy, after `out`.
    fn push_trim(&self, copy: bool, out: &mut Vec<TrimVertex>) {
        if self.trim_traced.is_empty() {
            out.extend_from_slice(&self.trim);
            return;
        }
        let both = self.trim_traced.iter().zip(&self.trim).enumerate();
        out.extend(both.map(
            |(v, (&traced, &other))| {
                if self.traced(copy, v) { traced } else { other }
            },
        ));
    }

    /// Makes `stiff`, of the piece or of its copy, at least what it is beside the slits.
    fn stiffen(&self, copy: bool, stiff: &mut [f32]) {
        let [traced, other] = &self.slit_stiff;
        for (v, (own, (&traced, &other))) in
            stiff.iter_mut().zip(traced.iter().zip(other)).enumerate()
        {
            *own = own.max(if self.traced(copy, v) { traced } else { other });
        }
    }

    /// Empties what the table says of the piece, keeping the buffers and the mesh.
    fn reuse_inputs(&mut self, id: SlotId) {
        if self.id != id {
            self.reuse(id);
        }
        self.centre.clear();
        self.gather.clear();
        self.copy = false;
    }
}

/// The pieces of `slots` as the sewing reads them, in `buf` (emptied).
fn sew_list<'a>(
    buf: &mut Vec<SewPiece<'static>>,
    slots: &'a [Slot],
    pattern: &'a PatternScene,
) -> Result<Vec<SewPiece<'a>>, DrapeUnavailable> {
    let mut list = recycle_sew(std::mem::take(buf));
    for slot in slots {
        let outline = match slot.id {
            SlotId::Piece(id) => pattern.opened(id),
            SlotId::Flounce(_) => Some(&slot.mesh_outline),
        };
        let Some(outline) = outline else {
            *buf = recycle_sew(list);
            return Err(DrapeUnavailable::NotSewn);
        };
        list.push(SewPiece {
            outline,
            centre: &slot.centre,
            gather: &slot.gather,
            copy: slot.copy,
        });
    }
    Ok(list)
}

/// A count of rings.
fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Whether `a` and `b` are the same outline, the points to the bit.
fn same_outline(a: &PatternPiece, b: &PatternPiece) -> bool {
    a == b
        && a.points.len() == b.points.len()
        && a.points
            .iter()
            .zip(&b.points)
            .all(|(p, q)| p.x.to_bits() == q.x.to_bits() && p.y.to_bits() == q.y.to_bits())
}

/// The empty vector `v` with another lifetime, keeping its allocation (as in the pattern
/// scene): the lists borrow the slots and the table for one call only.
fn recycle_sew<'a, 'b>(mut v: Vec<SewPiece<'a>>) -> Vec<SewPiece<'b>> {
    v.clear();
    // In-place collect of an empty vector into one of a type with the same layout: the
    // allocation is reused and the closure never runs.
    v.into_iter()
        .map(|_| -> SewPiece<'b> { unreachable!("the vector is empty") })
        .collect()
}

/// [`recycle_sew`] for the meshes of the packing.
fn recycle_pack<'a, 'b>(mut v: Vec<PackPiece<'a>>) -> Vec<PackPiece<'b>> {
    v.clear();
    v.into_iter()
        .map(|_| -> PackPiece<'b> { unreachable!("the vector is empty") })
        .collect()
}
