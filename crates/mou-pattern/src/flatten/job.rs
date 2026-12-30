//! The flattening of a piece as a job that can be stopped and resumed (D35,
//! D39).
//!
//! ```text
//! start     conformal map (or the flattening the caller already had),
//!           matrix of the rigid steps, factorisation
//! advance   rigid steps, a few at a time, a score at the most; then, as
//!           one unit: the rim made true, the piece turned with the grain
//!           upright, the checks: the PREVIEW
//!           then the settling, a Newton step at a time, to where the
//!           energy is least; then again the rim made true and the checks:
//!           the PATTERN
//! preview   the same, but no farther than the preview
//! flat      what there is so far
//! ```
//!
//! How the steps are split among the calls of [`FlattenJob::advance`] does
//! not change the result: the state of the job after `k` units is the same
//! bytes whether they came one per call or all at once.
//!
//! # Preview and pattern
//!
//! The rigid steps make a pattern in a couple of milliseconds: its rim is
//! true and nothing is turned over. But they crawl along the bottom of a
//! flat valley, and where they stop the darts are not yet open as far as
//! they settle to: the rim is up to 15 mm from where the energy is least
//! (M3-T13). That is the **preview**: good to show while a line is being
//! dragged ([`FlattenJob::preview`], [`FlattenStage::Settling`]). The
//! **pattern** is where the piece settles ([`newton`](super::newton)): a
//! few Newton steps more, each a factorisation, some milliseconds in all
//! for a piece of a thousand triangles. It is a function of the piece
//! alone: the same to a ten-thousandth of a millimetre wherever the rigid
//! steps stopped, from a warm start as from a cold one, and whatever the
//! last digit of the positions ([`FlattenStats::settled`]). Until it is
//! there [`FlattenJob::flat`] stays the preview.
//!
//! # The frame of the result
//!
//! Millimetres, x to the right and **y up**, as the mathematics has it (who
//! draws on a screen with y down flips y, which leaves the piece looking
//! the same). The right side of the fabric faces the viewer: faces that are
//! counter-clockwise seen from outside the body are counter-clockwise here.
//!
//! The grain line is vertical: the up of the body, carried onto the piece
//! by the flattening and averaged over its area, points along +y (D35).
//! That average is `Σ_T A_T J_T ∇h` with `h` the height on the body and
//! `J_T` the map of triangle `T`, which is linear in the flattened vertices:
//! `Σ_v c_v U_v` with `c_v = Σ_T (n_T × E_v) · up / 2`, `E_v` the edge of
//! `T` opposite `v` (the gradient of the hat function of `v`, times the
//! area). A smooth function of the piece: it does not jump from one frame
//! to the next, nor from one size to the next. A piece that is level all
//! over (the average is under [`GRAIN_MIN`] of what an upright piece has)
//! has no up: for it the front of the body goes up, then its left.
//!
//! The centre of area of the piece, each vertex weighing as its share of
//! the area on the body, is at the origin.
//!
//! # A stretch of the rim kept straight
//!
//! A half piece that is cut on the fold of the fabric has the centre of the
//! garment along the fold, and a fold is a straight line: [`FlatShape`]
//! names the rim arcs that must come out on one. On the body that line is a
//! curve in space (the centre front goes over the bust and the belly); flat
//! it is as long as the curve, edge by edge, and the fabric inside takes up
//! what straightening it costs, which shows in how much the piece pulls.
//!
//! The vertices of the line are **taken out of the unknowns**: before the
//! first step each is put on the vertical through the origin, as far along
//! it as it is along the curve on the body, and no step moves it again (see
//! [`Arap::setup`](super::arap)). Three ways were weighed (M3-T13):
//!
//! - *one coordinate free* (x held, y left to the steps): what a whole
//!   symmetric piece would do. The two coordinates would no longer share a
//!   matrix: a second factorisation at the start and at every change of the
//!   links, and two solves a step instead of one with two columns. And the
//!   freedom is not worth having: the springs of the rim already hold every
//!   edge of it to hundredths of a millimetre of its length on the body;
//! - *a penalty*: the same two matrices, a line that is only nearly
//!   straight, and a stiff term that slows the steps down;
//! - *projecting* the line back after every step: the steps and the
//!   acceleration no longer minimise anything, so nothing says they stop.
//!
//! Held outright, the line costs nothing: the matrix has the pattern it had
//! and one factorisation; the line is straight and true to the last bit
//! instead of to a tolerance; and the piece cannot turn or slide, which is
//! what the steps spend most of their time on otherwise.
//!
//! **Beyond the line the rim goes on.** The piece is half of a whole one,
//! and the rim of the whole one does not end at the fold: the stretch that
//! leaves an end of the line is held there as the half of a rim that goes
//! on as its own mirror image, so that the piece opened along the fold has
//! no corner (see [`arap`](super::arap), "The rim goes on beyond the
//! fold"). Not where a dart opens at the end of the line. On those two
//! stretches the rod of the rim leaves out the edges too short for it, and
//! couples vertices that are not neighbours: a piece whose rim has such
//! edges there gets other entries in its matrix when the line is switched
//! on or off, and its structure is analysed again, once.
//!
//! The line is the grain of the piece and its vertical: the end that is
//! higher on the body is up (on a level line: the one more to the front,
//! then to the left), all its vertices have the same x, and the piece lies
//! on the side of it that keeps the right side of the fabric up.

use glam::{DVec2, DVec3};

use super::arap::{
    Arap, Closing, Link, RIM_BENDING_MM3, Rim, STEP_TOL_MM, Span, Step, rod_vertices,
};
use super::checks::{self, DartSpan, DartWidth, FlattenIssue, SLIVER_HEIGHT_MM, STRAIGHT_EAR_MM};
use super::distortion::stretch;
use super::lscm::signed_area;
use super::newton::{SETTLE_MAX_UNITS, SETTLE_TOL_MM, SETTLE_UNIT_STEPS, Unit};
use super::{FlattenError, FlattenWorkspace, lscm};
use crate::piece::{PieceMesh, RimKind};

/// The rigid steps stop here even if they still move the piece: the rim is
/// closed all the same, the checks say what the preview is worth, and the
/// settling takes the piece the rest of the way.
///
/// Measured (M3-T13b, `how_many_rigid_steps_before_the_settling` in
/// `mou-core`, 69 pieces of the reference and test garments): the rigid
/// steps make the rim true in a dozen steps and then crawl. After 10 of
/// them the preview is 16.3 mm from where the piece settles at worst, after
/// 100 it is 16.7; the settling takes 540 units in all from either; and
/// the whole work is 147 ms with 10 steps, 156 with 20, 205 with 100 (it
/// was 100 until the settling was there: without it the steps were all
/// there was). With 1 to 5 steps the settling starts from a rim that is
/// not yet true and takes 20% more units. So a few more than ten.
pub const MAX_ITERATIONS: u32 = 20;

/// The up of the body counts as the grain of a piece if, carried onto the
/// piece and averaged, it is at least this fraction of what it would be on
/// an upright piece.
pub const GRAIN_MIN: f64 = 0.05;

/// The up of the body, then what stands in for it on a level piece: the
/// front, the left.
const BODY_AXES: [DVec3; 3] = [DVec3::Y, DVec3::Z, DVec3::X];

/// What a flattened piece must be besides flat. The default asks for
/// nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FlatShape<'a> {
    /// Rim arcs ([`PieceMesh::rim_arcs`], by index) that follow each other
    /// along the rim, in its order, and do not go all the way round: they
    /// are flattened onto one straight line, which is the vertical of the
    /// piece and its grain. See the [module docs](self). Empty: no line is
    /// kept straight and the grain is the up of the body.
    pub straight: &'a [u32],
}

/// A flattened piece.
///
/// `clone_from` reuses the buffers of the piece it writes to: copying the
/// result of a job into a piece that has already held one as large does not
/// allocate.
#[derive(Debug, PartialEq, Default)]
pub struct FlatPiece {
    /// Per vertex: where it is on the table, mm, in the frame of the
    /// [module docs](self).
    pub uv: Vec<DVec2>,
    /// Per face: largest and smallest factor of a length, `σ1 ≥ σ2`. `1, 1`
    /// for a sliver (see [`checks`]). Empty until the job is done.
    pub sigma: Vec<[f32; 2]>,
    /// Per rim arc: its length on the body and on the table, mm, each added
    /// up as [`PieceMesh::arc_length`] does.
    pub arc_len: Vec<[f64; 2]>,
    /// How much the fabric **pulls**: the fraction by which the pattern is
    /// shorter than the body (0.06: six percent short), mean over the
    /// [`checks::STRAIN_PATCH_MM2`] of the piece where it is shortest. Per
    /// face it is `max(0, 1 − σ2)` ([`checks::tight`]). Never negative;
    /// beyond [`checks::TIGHT_NOTE`] the piece is snug, beyond
    /// [`checks::TIGHT_LIMIT`] it wants a dart. 0 until the job is done.
    pub tight: f32,
    /// The face in the middle of the patch that pulls most: where to point
    /// at, and where a dart should aim. Says nothing if `tight` is 0.
    pub tight_face: u32,
    /// How much fabric is **to spare**: the fraction by which the pattern
    /// is longer than the body (0.12: twelve percent long), mean over the
    /// [`checks::STRAIN_PATCH_MM2`] of the piece where it is longest. Per
    /// face it is `max(0, σ1 − 1)` ([`checks::loose`]). Never negative;
    /// beyond [`checks::LOOSE_LIMIT`] it is worth a note. 0 until the job
    /// is done.
    pub loose: f32,
    /// The face in the middle of the patch with most to spare. Says nothing
    /// if `loose` is 0.
    pub loose_face: u32,
    /// What is wrong, if anything; `None` until the job is done.
    pub issue: Option<FlattenIssue>,
    /// Only darts whose lips are `RimKind::Dart`; the legs of a V dart do not
    /// appear here.
    ///
    /// Per dart of the piece (an internal cut whose two lips meet at its
    /// apex), by increasing [`DartWidth::arc`]: how far apart its lips are
    /// in `uv`, at the mouth and where they are farthest. Always those of
    /// `uv` as the job wrote it: of the flattening, before the piece is
    /// lengthened or opened.
    pub darts: Vec<DartWidth>,
}

impl Clone for FlatPiece {
    fn clone(&self) -> Self {
        Self {
            uv: self.uv.clone(),
            sigma: self.sigma.clone(),
            arc_len: self.arc_len.clone(),
            tight: self.tight,
            tight_face: self.tight_face,
            loose: self.loose,
            loose_face: self.loose_face,
            issue: self.issue,
            darts: self.darts.clone(),
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.uv.clone_from(&source.uv);
        self.sigma.clone_from(&source.sigma);
        self.arc_len.clone_from(&source.arc_len);
        self.tight = source.tight;
        self.tight_face = source.tight_face;
        self.loose = source.loose;
        self.loose_face = source.loose_face;
        self.issue = source.issue;
        self.darts.clone_from(&source.darts);
    }
}

impl FlatPiece {
    fn clear(&mut self) {
        self.uv.clear();
        self.sigma.clear();
        self.arc_len.clear();
        self.tight = 0.0;
        self.tight_face = 0;
        self.loose = 0.0;
        self.loose_face = 0;
        self.issue = None;
        self.darts.clear();
    }
}

/// What a job did so far.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FlattenStats {
    /// It started from the flattening the caller gave, not from a conformal
    /// map.
    pub warm: bool,
    /// The structure of the matrix of the rigid steps was already there:
    /// nothing was analysed.
    pub reused_structure: bool,
    /// Rigid steps taken.
    pub iterations: u32,
    /// Accelerated steps turned down for a plain one.
    pub rejected: u32,

    /// Farthest the last step moved a vertex, mm.
    pub last_move_mm: f64,
    /// Energy at the start, mm².
    pub energy_start: f64,
    /// Energy now, mm²: while the steps run, that of the last iterate that
    /// was measured, which what is shown does not exceed and which never
    /// goes up unless a dart is tied; at the end, that of the piece before
    /// its rim is closed.
    pub energy: f64,
    /// What closing the rim did.
    pub closing: Closing,
    /// Points of the lips of the darts, and how many of them are held
    /// together because the lips would cross there: a dart that is all tied
    /// is not needed where it is.
    pub links: u32,
    pub tied: u32,
    /// Area of the piece on the body, mm².
    pub area_mm2: f64,
    /// Which of the body axes gave the grain: 0 the up, 1 the front, 2 the
    /// left; 3 if none did and the piece lies as the steps left it. With a
    /// line kept straight: the axis that said which of its ends is up.
    pub grain_axis: u8,
    /// Vertices of the line that is kept straight; 0 without one.
    pub straight: u32,
    /// Ends of that line where the rim is held as the half of a rim that
    /// goes on beyond the fold: 2, less those where a dart opens.
    pub fold_ends: u32,
    /// The piece is where it settles: the minimum of the energy, to
    /// [`SETTLE_TOL_MM`] on the rim. `false` while the job runs, and at the
    /// end if the settling could not get there.
    pub settled: bool,
    /// Units of the settling taken (Newton steps).
    pub settle_units: u32,
    /// How far the last unit of the settling would have moved the rim, mm:
    /// what is left to go, to the first order. 0 before the settling.
    pub residual_mm: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    /// Never started, or the start failed.
    #[default]
    Idle,
    /// Rigid steps to take.
    Steps,
    /// Steps over; the rim is still to close and the piece to check.
    Rough,
    /// The preview is there; the piece is settling.
    Settling,
    Done,
}

/// How far a [`FlattenJob`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlattenStage {
    /// Never started, or the start failed: nothing to do, nothing to show.
    Idle,
    /// The rigid steps are running: [`FlattenJob::flat`] is where they are,
    /// with no checks yet.
    Stepping,
    /// The **preview** is there: a pattern with a true rim, checked, good
    /// to show and to drag; it is not yet where the piece settles, and its
    /// darts may open a few millimetres more or less than they will.
    /// [`FlattenJob::flat`] stays the preview until the settling is over.
    Settling,
    /// Nothing left to do: [`FlattenJob::flat`] is the pattern.
    /// [`FlattenStats::settled`] says whether it got to where it settles.
    Done,
}

/// The flattening of one piece. See the [module docs](self).
///
/// Reused from one piece to the next: once its buffers have grown to the
/// size of a piece it does not allocate, and a piece with the same
/// triangles as the last ([`PieceMesh::same_shape`]) reuses the structure of
/// the factorisations, so `faer` does not allocate either.
#[derive(Debug, Default)]
pub struct FlattenJob {
    ws: FlattenWorkspace,
    arap: Arap,
    /// From the piece: positions, rim, stretches of the rim and their
    /// lengths on the body.
    pos: Vec<DVec3>,
    rim: Vec<u32>,
    spans: Vec<Span>,
    targets: Vec<f64>,
    /// The points of the lips of the darts, two by two; the same as pairs
    /// of vertices, sorted, for the pattern of the matrix.
    links: Vec<Link>,
    link_pairs: Vec<[u32; 2]>,
    /// The darts: for each, its two lips and which of `links` are its.
    dart_spans: Vec<DartSpan>,
    /// Per vertex: `c_v` of the [module docs](self) for each of
    /// `BODY_AXES`, and its share of the area.
    grain: Vec<[f64; 3]>,
    mass: Vec<f64>,
    /// Per face: its area on the body, mm²; negative for a sliver, and for
    /// an ear of the line that is kept straight.
    face_area: Vec<f32>,
    /// Where the steps start from; and a copy of the last flattening, for
    /// [`FlattenJob::restart`].
    seed: Vec<DVec2>,
    last: Vec<DVec2>,
    /// The rim arcs that are kept straight ([`FlatShape::straight`]), as
    /// the last start had them; the vertices of that line in the order of
    /// the rim, and where each is held; the body axis that said which end
    /// is up (3: none).
    straight: Vec<u32>,
    line: Vec<u32>,
    line_at: Vec<DVec2>,
    line_axis: u8,
    /// Per vertex: whether it is on that line. Empty without one.
    on_line: Vec<bool>,
    /// The ends of that line beyond which the rim goes on as its mirror
    /// image ([`Rim::mirrored`]); the vertices of a stretch the rod of the
    /// rim goes through, scratch of [`FlattenJob::link`].
    line_ends: Vec<(u32, bool)>,
    rod: Vec<u32>,
    /// Where the steps stop, if not at [`MAX_ITERATIONS`] and
    /// [`STEP_TOL_MM`]: see [`FlattenJob::set_step_limits`].
    limits: Option<(u32, f64)>,
    /// The same for the settling: [`FlattenJob::set_settle_limits`].
    settle_limits: Option<(u32, f64)>,
    /// How stiff the rim is against bending, if not [`RIM_BENDING_MM3`]:
    /// [`FlattenJob::set_rim_bending`].
    bending: Option<f64>,
    phase: Phase,
    flat: FlatPiece,
    stats: FlattenStats,
    checks: checks::Scratch,
}

impl FlattenJob {
    /// A job with nothing to do.
    pub fn new() -> Self {
        Self::default()
    }

    /// For the probes that ask how far from settled a pattern is when the
    /// steps stop (M3-T13): from the next start on, the steps stop after
    /// `steps` of them, or when one moves no vertex by more than `tol_mm`,
    /// instead of at [`MAX_ITERATIONS`] and [`STEP_TOL_MM`]. `None`: back to
    /// those. Nothing that makes patterns calls this: the budget of a
    /// flattening is counted in steps.
    pub fn set_step_limits(&mut self, limits: Option<(u32, f64)>) {
        self.limits = limits;
    }

    /// For the probes and the tests of the settling (M3-T13b): from the
    /// next start on, it takes `units` at the most and is over when a unit
    /// would move the rim by no more than `tol_mm`, instead of
    /// [`SETTLE_MAX_UNITS`] and [`SETTLE_TOL_MM`]. With no units the job
    /// ends on its preview. `None`: back to those.
    pub fn set_settle_limits(&mut self, limits: Option<(u32, f64)>) {
        self.settle_limits = limits;
    }

    /// For the probe that says how stiff the rim should be (M3-T13b): from
    /// the next start on the rim is as stiff against bending as `mm3` says
    /// instead of [`RIM_BENDING_MM3`]; 0: not at all. `None`: back to that.
    pub fn set_rim_bending(&mut self, mm3: Option<f64>) {
        self.bending = mm3;
    }

    /// Starts the flattening of `mesh` with its vertices at `pos`
    /// ([`PieceMesh::positions`]). What the job was doing is dropped.
    ///
    /// `warm`: a flattening of the same piece ([`PieceMesh::same_shape`]) on
    /// other positions, to start from instead of the conformal map: the
    /// `uv` of the [`FlatPiece`] this piece had before. It is used if it
    /// has a point per vertex, all finite, and the right side up; else it
    /// is ignored.
    ///
    /// On return [`FlattenJob::flat`] is the starting point, turned with
    /// the grain upright: something to show at once (D35).
    ///
    /// # Errors
    /// See [`FlattenError`]. After an error the job has nothing to do and
    /// [`FlattenJob::flat`] is empty. Never panics.
    pub fn start(
        &mut self,
        mesh: &PieceMesh,
        pos: &[DVec3],
        warm: Option<&[DVec2]>,
    ) -> Result<(), FlattenError> {
        self.start_shaped(mesh, pos, warm, FlatShape::default())
    }

    /// [`FlattenJob::start`] for a piece that must have the shape `shape`:
    /// a stretch of its rim on a straight line, which is then the vertical
    /// of the piece. See the [module docs](self). With the default shape it
    /// is [`FlattenJob::start`], to the byte.
    ///
    /// # Errors
    /// As [`FlattenJob::start`]; and [`FlattenError::Mismatch`] if
    /// [`FlatShape::straight`] names an arc the piece has not, arcs that do
    /// not follow each other along the rim, or the whole rim;
    /// [`FlattenError::Degenerate`] if the line has no length on the body.
    pub fn start_shaped(
        &mut self,
        mesh: &PieceMesh,
        pos: &[DVec3],
        warm: Option<&[DVec2]>,
        shape: FlatShape<'_>,
    ) -> Result<(), FlattenError> {
        self.straight.clear();
        self.straight.extend_from_slice(shape.straight);
        self.launch(mesh, pos, warm)
    }

    /// [`FlattenJob::start_shaped`] from the flattening the job has now and
    /// with the shape of its last start: for the piece it has just
    /// flattened, or is flattening, on new positions (the same triangles:
    /// [`PieceMesh::same_shape`]). If the job has nothing, or what it has
    /// does not fit, it starts from the conformal map.
    ///
    /// # Errors
    /// As [`FlattenJob::start_shaped`].
    pub fn restart(&mut self, mesh: &PieceMesh, pos: &[DVec3]) -> Result<(), FlattenError> {
        let mut last = std::mem::take(&mut self.last);
        last.clear();
        last.extend_from_slice(&self.flat.uv);
        let result = self.launch(mesh, pos, Some(&last));
        self.last = last;
        result
    }

    /// Starts with the shape that is in `self.straight`.
    fn launch(
        &mut self,
        mesh: &PieceMesh,
        pos: &[DVec3],
        warm: Option<&[DVec2]>,
    ) -> Result<(), FlattenError> {
        let _span = tracing::trace_span!("flatten_start").entered();
        self.phase = Phase::Idle;
        self.flat.clear();
        self.stats = FlattenStats::default();
        let result = self.begin(mesh, pos, warm);
        if result.is_ok() {
            self.phase = Phase::Steps;
            self.publish();
        }
        result
    }

    fn begin(
        &mut self,
        mesh: &PieceMesh,
        pos: &[DVec3],
        warm: Option<&[DVec2]>,
    ) -> Result<(), FlattenError> {
        let topo = &mesh.topo;
        let n = topo.vertex_count() as usize;
        if topo.face_count() == 0 || mesh.rim.len() < 3 {
            return Err(FlattenError::Empty);
        }
        let stretches_fit = mesh
            .rim_arcs
            .iter()
            .all(|arc| arc.rim.start < arc.rim.end && arc.rim.end as usize <= mesh.rim.len());
        if pos.len() != n || mesh.rim.iter().any(|&v| v as usize >= n) || !stretches_fit {
            return Err(FlattenError::Mismatch);
        }
        if !pos.iter().all(|p| p.is_finite()) {
            return Err(FlattenError::NonFinite);
        }

        let warm = warm.filter(|uv| {
            uv.len() == n
                && uv.iter().all(|p| p.is_finite())
                && signed_area(topo.triangles(), uv) > 0.0
        });
        if let Some(uv) = warm {
            self.seed.clear();
            self.seed.extend_from_slice(uv);
            self.stats.warm = true;
        } else {
            lscm(mesh, pos, &mut self.ws, &mut self.seed)?;
        }
        self.lay_line(mesh, pos)?;
        let bending = self.bending.unwrap_or(RIM_BENDING_MM3);
        self.link(mesh, pos, bending);
        self.stats.reused_structure = {
            let _span = tracing::trace_span!("arap_analyse").entered();
            self.ws.prepare_rigid(topo, &self.link_pairs)?
        };
        self.spans.clear();
        self.spans.extend(mesh.rim_arcs.iter().map(|arc| Span {
            start: arc.rim.start,
            end: arc.rim.end,
            reversed: arc.reversed,
        }));
        self.arap.setup(
            &mut self.ws,
            pos,
            &self.seed,
            &Rim {
                vertices: &mesh.rim,
                spans: &self.spans,
                links: &self.links,
                held: &self.line,
                bending,
                mirrored: &self.line_ends,
            },
        )?;
        self.stats.tied = self.arap.tied();
        self.stats.fold_ends = u32::try_from(self.arap.fold_ends.len()).unwrap_or(u32::MAX);
        self.stats.energy_start = self.arap.measure(&mut self.ws);
        self.stats.energy = self.stats.energy_start;

        self.pos.clear();
        self.pos.extend_from_slice(pos);
        self.rim.clear();
        self.rim.extend_from_slice(&mesh.rim);
        self.targets.clear();
        self.targets
            .extend((0..mesh.rim_arcs.len()).map(|arc| mesh.arc_length(arc, pos)));
        self.weigh(topo.triangles());
        Ok(())
    }

    /// The line that is kept straight: its vertices, where each is held,
    /// and the seed moved onto it. Nothing if no arc is to be straight.
    fn lay_line(&mut self, mesh: &PieceMesh, pos: &[DVec3]) -> Result<(), FlattenError> {
        self.line.clear();
        self.line_at.clear();
        self.line_axis = 3;
        self.on_line.clear();
        self.line_ends.clear();
        let rim = &mesh.rim;
        let count = rim.len();
        let arc_at = |i: u32| mesh.rim_arcs.get(i as usize).ok_or(FlattenError::Mismatch);
        let Some(&first) = self.straight.first() else {
            return Ok(());
        };
        // The arcs one after the other along the rim, and not all of it:
        // the line has two ends.
        let mut at = arc_at(first)?.rim.start as usize % count;
        let mut edges = 0;
        self.line.push(rim[at]);
        for &i in &self.straight {
            let arc = arc_at(i)?;
            edges += arc.len();
            if arc.rim.start as usize % count != at || edges >= count {
                return Err(FlattenError::Mismatch);
            }
            self.line
                .extend(arc.rim.clone().map(|k| rim[(k as usize + 1) % count]));
            at = arc.rim.end as usize % count;
        }
        // The line is a fold: beyond each of its ends the rim goes on as
        // its own image, unless a dart opens there (the fold passes through
        // its mouth, and how far a dart opens is not to be paid for).
        let arcs = mesh.rim_arcs.len();
        let last = self.straight[self.straight.len() - 1];
        let (before, after) = (
            (first as usize + arcs - 1) % arcs,
            (last as usize + 1) % arcs,
        );
        if !mesh.is_dart_lip(before) {
            self.line_ends.push((arc_at(first)?.rim.start, false));
        }
        if !mesh.is_dart_lip(after) {
            self.line_ends.push((arc_at(last)?.rim.end, true));
        }
        // No vertex twice: a rim that touches itself there has no straight
        // line to be on.
        self.on_line.resize(pos.len(), false);
        for &v in &self.line {
            if std::mem::replace(&mut self.on_line[v as usize], true) {
                return Err(FlattenError::Mismatch);
            }
        }

        // Along the line as far as along the curve on the body, edge by
        // edge.
        let mut along = 0.0;
        self.line_at.push(DVec2::ZERO);
        for pair in self.line.windows(2) {
            along += pos[pair[0] as usize].distance(pos[pair[1] as usize]);
            self.line_at.push(DVec2::new(0.0, along));
        }
        if !along.is_finite() || along <= 0.0 {
            return Err(FlattenError::Degenerate);
        }
        // Which end is up: the first axis of the body the chord of the
        // line has enough of. If the rim runs down the line, so does y.
        let chord = pos[self.line[self.line.len() - 1] as usize] - pos[self.line[0] as usize];
        let rise = BODY_AXES
            .iter()
            .map(|axis| chord.dot(*axis))
            .position(|rise| rise.abs() >= GRAIN_MIN * chord.length() && rise != 0.0);
        if let Some(axis) = rise {
            self.line_axis = u8::try_from(axis).unwrap_or(3);
            if chord.dot(BODY_AXES[axis]) < 0.0 {
                for at in &mut self.line_at {
                    at.y = -at.y;
                }
            }
        }

        // The seed onto the line: turned and shifted, as a rigid piece, to
        // where its own line is nearest to the straight one (the rotation
        // that takes the one to the other at best in the least squares
        // sense, about their centres: cosine and sine are the sums of the
        // dot and of the cross products, normalised; no angle is computed,
        // so no function that differs from one machine to the next), then
        // the vertices of the line put where they are held.
        let share = 1.0 / f64::from(u32::try_from(self.line.len()).unwrap_or(u32::MAX));
        let (mut from, mut to) = (DVec2::ZERO, DVec2::ZERO);
        for (&v, &at) in self.line.iter().zip(&self.line_at) {
            from += self.seed[v as usize];
            to += at;
        }
        let (from, to) = (from * share, to * share);
        let mut turn = DVec2::ZERO;
        for (&v, &at) in self.line.iter().zip(&self.line_at) {
            let (a, b) = (self.seed[v as usize] - from, at - to);
            turn += DVec2::new(a.dot(b), a.perp_dot(b));
        }
        let turn = turn.try_normalize().unwrap_or(DVec2::X);
        for p in &mut self.seed {
            let q = *p - from;
            *p = to + DVec2::new(turn.x * q.x - turn.y * q.y, turn.x * q.y + turn.y * q.x);
        }
        for (&v, &at) in self.line.iter().zip(&self.line_at) {
            self.seed[v as usize] = at;
        }
        self.stats.straight = u32::try_from(self.line.len()).unwrap_or(u32::MAX);
        Ok(())
    }

    /// The links between the lips of the darts of `mesh`: for every cut
    /// from the rim into the piece, the vertices of its two sides that are
    /// the same point on the body, in the order of the curve.
    ///
    /// And the pairs of vertices that the bending of the rim couples, with
    /// the vertices at `pos` and a rim as stiff against bending as
    /// `bending` (mm³).
    fn link(&mut self, mesh: &PieceMesh, pos: &[DVec3], bending: f64) {
        self.links.clear();
        self.link_pairs.clear();
        self.dart_spans.clear();
        let rim = &mesh.rim;
        for (i, lip) in mesh.rim_arcs.iter().enumerate() {
            if lip.kind != RimKind::Dart || lip.reversed {
                continue;
            }
            let Some(other) = mesh.dart_mate(i).map(|mate| &mesh.rim_arcs[mate]) else {
                continue;
            };
            if other.kind != RimKind::Dart || other.len() != lip.len() {
                continue;
            }
            // Only a dart: two lips that follow each other on the rim, with
            // the apex between them. The two sides of a line that opens a
            // ring (D34) are lips too, but they end up at the two ends of
            // the piece, with all of it in between: "to the right of this
            // lip" says nothing about them. If those overlap, the piece
            // overlaps.
            let follows = |first: &crate::piece::RimArc, second: &crate::piece::RimArc| {
                first.rim.end as usize % rim.len() == second.rim.start as usize % rim.len()
            };
            // The apex: where the first of the two ends and the second
            // starts.
            let apex_last = follows(lip, other);
            let apex = if apex_last {
                rim[lip.rim.end as usize % rim.len()]
            } else if follows(other, lip) {
                rim[lip.rim.start as usize % rim.len()]
            } else {
                continue;
            };
            let first_link = self.links.len();
            // Along the curve: this lip runs with it, the other against.
            let last = lip.len();
            let a = |k: usize| rim[(lip.rim.start as usize + k) % rim.len()];
            let b = |k: usize| rim[(other.rim.end as usize - k) % rim.len()];
            for k in 0..=last {
                // The apex of a dart is one vertex: nothing to hold.
                if a(k) == b(k) {
                    continue;
                }
                let (before, after) = (k.saturating_sub(1), (k + 1).min(last));
                self.links.push(Link {
                    a: a(k),
                    b: b(k),
                    a_along: [a(before), a(after)],
                    b_along: [b(before), b(after)],
                    apex,
                });
                self.link_pairs.push([a(k).min(b(k)), a(k).max(b(k))]);
            }
            // The links run along the curve: the one at the mouth is the
            // one farthest from the apex.
            if let (Ok(arc), Some(mate)) = (u32::try_from(i), mesh.dart_mate(i))
                && first_link < self.links.len()
            {
                self.dart_spans.push(DartSpan {
                    arc,
                    mate: u32::try_from(mate).unwrap_or(u32::MAX),
                    links: first_link..self.links.len(),
                    mouth_first: apex_last,
                });
            }
        }
        // The two neighbours of every vertex of the rod inside a stretch of
        // the rim: the bending of the rim there couples them in the matrix
        // of the settling (the matrix of the rigid steps has a zero for
        // them). Where the rod leaves vertices out, its edges are not
        // edges of the mesh: they are pairs too.
        let count = rim.len();
        let len =
            |k: usize| pos[rim[k % count] as usize].distance(pos[rim[(k + 1) % count] as usize]);
        for arc in &mesh.rim_arcs {
            let span = Span {
                start: arc.rim.start,
                end: arc.rim.end,
                reversed: arc.reversed,
            };
            rod_vertices(span, bending, len, &mut self.rod);
            for triple in self.rod.windows(3) {
                let [before, at, after] = [0, 1, 2].map(|i| rim[triple[i] as usize % count]);
                if before != after {
                    self.link_pairs.push([before.min(after), before.max(after)]);
                }
                for (k, pair) in [[before, at], [at, after]].into_iter().enumerate() {
                    if triple[k + 1] - triple[k] > 1 && pair[0] != pair[1] {
                        self.link_pairs
                            .push([pair[0].min(pair[1]), pair[0].max(pair[1])]);
                    }
                }
            }
        }
        self.link_pairs.sort_unstable();
        self.link_pairs.dedup();
        self.stats.links = u32::try_from(self.links.len()).unwrap_or(u32::MAX);
    }

    /// Per vertex, what it counts in the grain and in the centre of the
    /// piece; per face, its area.
    fn weigh(&mut self, tris: &[[u32; 3]]) {
        let n = self.pos.len();
        self.grain.clear();
        self.grain.resize(n, [0.0; 3]);
        self.mass.clear();
        self.mass.resize(n, 0.0);
        self.face_area.clear();
        let mut total = 0.0;
        for tri in tris {
            let p = tri.map(|v| self.pos[v as usize]);
            let normal = (p[1] - p[0]).cross(p[2] - p[0]);
            let twice = normal.length();
            let area = 0.5 * twice;
            // Rounded for the tint and the stretch of the piece, where a
            // part in ten million of an area does not matter.
            #[allow(clippy::cast_possible_truncation)]
            let area_f32 = area as f32;
            // A triangle with its three corners on the line that is kept
            // straight is flattened to nothing: if it is low enough, it is
            // no more fabric than a sliver is (`STRAIGHT_EAR_MM`).
            let ear = !self.on_line.is_empty() && tri.iter().all(|&v| self.on_line[v as usize]);
            let floor = if ear {
                STRAIGHT_EAR_MM
            } else {
                SLIVER_HEIGHT_MM
            };
            self.face_area.push(if checks::height(p) < floor {
                -area_f32
            } else {
                area_f32
            });
            // No area (or not a number): nothing to weigh.
            if twice.is_nan() || twice <= 0.0 {
                continue;
            }
            total += area;
            let normal = normal / twice;
            for (corner, &v) in tri.iter().enumerate() {
                let opposite = p[(corner + 2) % 3] - p[(corner + 1) % 3];
                let gradient = 0.5 * normal.cross(opposite);
                for (axis, coefficient) in BODY_AXES.iter().zip(&mut self.grain[v as usize]) {
                    *coefficient += gradient.dot(*axis);
                }
                self.mass[v as usize] += area / 3.0;
            }
        }
        self.stats.area_mm2 = total;
    }

    /// Takes up to `max_iters` units of work: rigid steps, the unit that
    /// makes the rim true and checks the piece (the preview), then the
    /// settling. Returns whether the job is done; then [`FlattenJob::flat`]
    /// is the pattern, with its issue if it has one. Until then it is the
    /// piece as the steps have it so far, good enough to show (D35), and
    /// from the preview on a checked pattern that only has not settled yet
    /// (see the [module docs](self)).
    ///
    /// A rigid step costs one solve of the system of the piece; the unit
    /// of the preview about as many as the piece has rim arcs; a unit of
    /// the settling a factorisation of a matrix twice as large, and counts
    /// as [`SETTLE_UNIT_STEPS`] units: a call takes one of those at least,
    /// whatever `max_iters`, and no second one unless it has as many units
    /// left. `advance(0)` does nothing. A job that was never started, or
    /// whose start failed, is done.
    pub fn advance(&mut self, max_iters: u32) -> bool {
        self.run(max_iters, false);
        self.is_done()
    }

    /// [`FlattenJob::advance`] that goes no farther than the preview: it
    /// takes up to `max_iters` rigid steps and the unit that makes the rim
    /// true and checks the piece, and returns whether the preview is there
    /// (then [`FlattenJob::stage`] is past [`FlattenStage::Stepping`]). What
    /// a frame can pay for while the user drags; [`FlattenJob::advance`]
    /// takes it from there to the pattern.
    pub fn preview(&mut self, max_iters: u32) -> bool {
        self.run(max_iters, true);
        self.stage() != FlattenStage::Stepping
    }

    /// How far the job is. See [`FlattenStage`].
    pub fn stage(&self) -> FlattenStage {
        match self.phase {
            Phase::Idle => FlattenStage::Idle,
            Phase::Steps | Phase::Rough => FlattenStage::Stepping,
            Phase::Settling => FlattenStage::Settling,
            Phase::Done => FlattenStage::Done,
        }
    }

    /// Up to `max_iters` units of work; with `to_preview`, none of the
    /// settling.
    fn run(&mut self, max_iters: u32, to_preview: bool) {
        if matches!(self.phase, Phase::Idle | Phase::Done) || max_iters == 0 {
            return;
        }
        let _span = tracing::trace_span!("flatten_advance").entered();
        let (most, still) = self.limits.unwrap_or((MAX_ITERATIONS, STEP_TOL_MM));
        let mut left = max_iters;
        while left > 0 {
            match self.phase {
                Phase::Idle | Phase::Done => return,
                Phase::Settling => {
                    if to_preview {
                        return;
                    }
                    // A unit of the settling weighs as many rigid steps:
                    // at least one is taken, whatever is left.
                    left = left.saturating_sub(SETTLE_UNIT_STEPS);
                    if self.settle() {
                        self.finish();
                        return;
                    }
                }
                Phase::Rough => {
                    left -= 1;
                    self.show();
                }
                Phase::Steps => {
                    left -= 1;
                    match self.arap.step(&mut self.ws) {
                        Ok(Step::Retied) => {
                            self.stats.iterations += 1;
                            if self.stats.iterations >= most {
                                self.phase = Phase::Rough;
                            }
                        }
                        Ok(Step::Moved(by)) => {
                            self.stats.iterations += 1;
                            self.stats.last_move_mm = by;
                            if by <= still || self.stats.iterations >= most {
                                self.phase = Phase::Rough;
                            }
                        }
                        // The numbers went wrong: the last good iterate is
                        // what there is, and the checks say what it is
                        // worth.
                        Ok(Step::Stuck) | Err(_) => self.phase = Phase::Rough,
                    }
                }
            }
        }
        // While the steps run, what is shown is where they are; once the
        // preview is there it stays until the piece has settled.
        if matches!(self.phase, Phase::Steps | Phase::Rough) {
            self.stats.rejected = self.arap.rejected;
            self.stats.tied = self.arap.tied();
            // The energy of the last iterate that was measured: what is
            // shown is a plain step from it, and costs no more.
            if self.arap.energy.is_finite() {
                self.stats.energy = self.arap.energy;
            }
            self.publish();
        }
    }

    /// One unit of the settling. Returns whether it is over: the piece has
    /// arrived, or cannot, or has had all the units it may.
    fn settle(&mut self) -> bool {
        let (most, tol) = self
            .settle_limits
            .unwrap_or((SETTLE_MAX_UNITS, SETTLE_TOL_MM));
        if self.stats.settle_units >= most {
            return true;
        }
        self.stats.settle_units += 1;
        let _span = tracing::trace_span!("flatten_settle").entered();
        match self.arap.newton_unit(&mut self.ws, &self.rim, tol) {
            Ok(Unit::Moved(reach)) => {
                self.stats.residual_mm = reach;
                false
            }
            Ok(Unit::There(reach)) => {
                self.stats.residual_mm = reach;
                // The links, with the piece where it settles: if one
                // changes state the energy is another, and so is its
                // minimum.
                match self.arap.retie_settled(&mut self.ws) {
                    Ok(true) => false,
                    Ok(false) => {
                        self.stats.settled = true;
                        true
                    }
                    Err(_) => true,
                }
            }
            Ok(Unit::Stuck) | Err(_) => true,
        }
    }

    /// The parts of the job, for the tests of the settling.
    #[cfg(test)]
    pub(super) fn parts(&mut self) -> (&mut Arap, &mut FlattenWorkspace, &[u32]) {
        (&mut self.arap, &mut self.ws, &self.rim)
    }

    /// Whether there is nothing left to do.
    pub fn is_done(&self) -> bool {
        matches!(self.phase, Phase::Idle | Phase::Done)
    }

    /// The flattened piece: see [`FlattenJob::advance`]. Empty before the
    /// first start and after one that failed.
    pub fn flat(&self) -> &FlatPiece {
        &self.flat
    }

    /// What the job did so far.
    pub fn stats(&self) -> &FlattenStats {
        &self.stats
    }

    /// The buffers of the factorisations, for who wants to know their size
    /// or to make the job forget its last piece.
    pub fn workspace(&mut self) -> &mut FlattenWorkspace {
        &mut self.ws
    }

    /// The unit that ends the rigid steps: the rim made true, the checks.
    /// What there is then is the preview.
    fn show(&mut self) {
        self.arap.settle();
        self.wrap_up();
        self.phase = Phase::Settling;
    }

    /// The last unit of work: the rim of the settled piece made true, the
    /// checks.
    fn finish(&mut self) {
        self.wrap_up();
        self.phase = Phase::Done;
    }

    /// The rim of the iterate closed on its lengths, the piece turned and
    /// checked.
    fn wrap_up(&mut self) {
        self.stats.rejected = self.arap.rejected;
        self.stats.tied = self.arap.tied();
        self.stats.energy = self.arap.measure(&mut self.ws);
        // A failure leaves the rim as the steps had it: the check of the
        // rim says so.
        {
            let _span = tracing::trace_span!("rim_close").entered();
            if let Ok(closing) = self.arap.close(&mut self.ws, &self.spans, &self.targets) {
                self.stats.closing = closing;
            }
        }
        self.publish();
        {
            let _span = tracing::trace_span!("flatten_checks").entered();
            self.inspect();
        }
    }

    /// Writes the iterate into `flat`, in the frame of the result, with the
    /// lengths of the rim arcs.
    fn publish(&mut self) {
        let n = self.pos.len();
        let (xu, xv) = self.arap.shown().split_at(n);
        let at = |v: usize| DVec2::new(xu[v], xv[v]);
        let mut carried = [DVec2::ZERO; 3];
        let mut centre = DVec2::ZERO;
        for v in 0..n {
            let p = at(v);
            for (sum, coefficient) in carried.iter_mut().zip(self.grain[v]) {
                *sum += coefficient * p;
            }
            centre += self.mass[v] * p;
        }
        let area = self.stats.area_mm2;
        centre /= area;
        // The first axis of the body that the piece has enough of. Turning
        // by `i conj(g)` takes the unit vector `g` to +y. A piece with a
        // line kept straight is upright as it is: the line is its grain.
        let (turn, grain_axis) = if self.line.is_empty() {
            let axis = carried
                .iter()
                .position(|g| g.length() >= GRAIN_MIN * area && g.length().is_finite());
            let turn = axis.map_or(DVec2::X, |axis| {
                let g = carried[axis].normalize();
                DVec2::new(g.y, g.x)
            });
            (turn, axis.map_or(3, |axis| u8::try_from(axis).unwrap_or(3)))
        } else {
            (DVec2::X, self.line_axis)
        };
        self.stats.grain_axis = grain_axis;
        let uv = &mut self.flat.uv;
        uv.clear();
        uv.extend((0..n).map(|v| {
            let p = at(v) - centre;
            DVec2::new(turn.x * p.x - turn.y * p.y, turn.x * p.y + turn.y * p.x)
        }));

        // The lengths, added up along the curve as `PieceMesh::arc_length`
        // does, so that the two sides of a seam add the same edges in the
        // same order.
        let rim = &self.rim;
        let corner = |k: u32| uv[rim[k as usize % rim.len()] as usize];
        self.flat.arc_len.clear();
        for (span, &target) in self.spans.iter().zip(&self.targets) {
            let mut total = 0.0;
            if span.reversed {
                for k in (span.start..span.end).rev() {
                    total += corner(k + 1).distance(corner(k));
                }
            } else {
                for k in span.start..span.end {
                    total += corner(k).distance(corner(k + 1));
                }
            }
            self.flat.arc_len.push([target, total]);
        }
        checks::dart_widths(&self.dart_spans, &self.links, uv, &mut self.flat.darts);
    }

    /// Stretch of every face, how much the piece pulls and has to spare,
    /// and what is wrong.
    fn inspect(&mut self) {
        let tris = self.ws.shape.as_chunks::<3>().0;
        let (pos, uv) = (&self.pos, &self.flat.uv);
        let sigma = &mut self.flat.sigma;
        sigma.clear();
        for (tri, &area) in tris.iter().zip(&self.face_area) {
            let measured = if area > 0.0 {
                stretch(tri.map(|v| pos[v as usize]), tri.map(|v| uv[v as usize]))
            } else {
                None
            };
            // Rounded for the tint: seven digits of a factor near 1.
            #[allow(clippy::cast_possible_truncation)]
            sigma.push(measured.map_or([1.0, 1.0], |s| s.sigma.map(|s| s as f32)));
        }
        // From the factors as they are kept, so that who reads `sigma`
        // finds the same numbers. A sliver is `1, 1`: neither.
        let sigma = &self.flat.sigma;
        let of = |face: u32| sigma[face as usize].map(f64::from);
        let (tight, tight_face) = self
            .checks
            .worst_patch(&self.face_area, |face| checks::tight(of(face)));
        let (loose, loose_face) = self
            .checks
            .worst_patch(&self.face_area, |face| checks::loose(of(face)));
        self.flat.tight = tight;
        self.flat.tight_face = tight_face;
        self.flat.loose = loose;
        self.flat.loose_face = loose_face;

        self.flat.issue = if let Some((faces, face)) = checks::flipped(tris, &self.face_area, uv) {
            Some(FlattenIssue::Flipped { faces, face })
        } else if self.checks.overlaps(&self.rim, uv) {
            Some(FlattenIssue::Overlap)
        } else if let Some((arc, mm)) = checks::rim_off(&self.flat.arc_len) {
            Some(FlattenIssue::EdgeOff { arc, mm })
        } else {
            FlattenIssue::of_strain((tight, tight_face), (loose, loose_face))
        };
    }
}
