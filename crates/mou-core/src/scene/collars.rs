//! The shirt collars of the document on the pattern (M10, `docs/plans/M10-colletto.md`): for every
//! line with one, the neckline it is on, and the two pieces to cut. It is derived data: never in the
//! file.
//!
//! - **Which ring**: a closed one that goes round the neck alone, over both shoulders, of a garment
//!   drawn with the mirror ([`round_the_neck`]). How near the neck it is, and whether it is tighter
//!   than it, are read on the neutral body, so that the answer is one for all the sizes.
//! - **Where it opens**: at the centre front and nowhere else. The opening found by itself (D116) at
//!   the back is none: with buttons down the front there is no need of it.
//! - **How long**: the neckline as sewn and, at each end, the upper end of the lap of the buttons as
//!   it is cut ([`HeldLap::top_mm`]), so that the stand ends flush with the edge of the front. With a
//!   zip or a front left open the two ends meet at the centre.
//! - **Its button** is as those of the front up to [`COLLAR_BUTTON_MAX_MM`], and that wide for the
//!   larger ones: more does not lie on the stand.
//!
//! It is found before the bands, the facings and the flounce, which leave its neckline alone, and cut
//! after the laps. Nothing is allocated once the buffers have grown.

use glam::{DVec2, DVec3};
use mou_io::lang::{DerivedPiece, Lang};
use mou_io::pdf::{CollarNotch, CollarNote, CollarRefusal, Collars};
use mou_mesh::body::{BodyAsset, LandmarkKey, RefLineKey};
use mou_pattern::allowance::{
    AllowanceError, AllowanceWorkspace, Allowances, CutLine, NotchMark, Sewing, cut_line_with,
    notch_marks,
};
use mou_pattern::band::{
    BAND_ALLOWANCE_MM, BAND_OVERLAP_MM, BandCorner, BandInput, BandPiece, BandSpec, waistband,
};
use mou_pattern::collar::{
    COLLAR_BUTTON_MAX_MM, CollarError, CollarInput, CollarPart, CollarPiece, STAND_MM, collar,
};
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::rings::{Place, RingEdge};
use mou_pattern::seams::Notch;
use mou_pattern::sheet::{CentreSide, PrintCentre, PrintPiece};
use mou_pattern::turn::Turns;

use super::bands::{BandWork, BandsInput, StartKind, lap_beside, meets, neutral, once_each, small};
use super::closures::runs_along;
use super::facings::dart_notch;
use super::names::CutName;
use super::worn_collar::CollarOn;
use crate::lines::CurveId;
use crate::update::{CollarChip, CollarProblem};

/// The edges of the two pieces: the sewn one, the centre back, the upper or outer one, the front end.
const EDGES: usize = 4;

/// The edge on the fold of the fabric, and that of the stand the collar is sewn to.
const FOLD_EDGE: usize = 1;
const STAND_TOP: u32 = 2;

/// How many pieces a collar is, as `mou_io::pdf` counts them.
pub(crate) const COLLAR_PARTS: usize = 2;

/// A neckline this far from the base of the neck, on the average or at one point, mm on the neutral
/// body, is no place for a stand: it would not touch the neck. The necklines of the golden garments
/// are within 0.5 and 1.6, every other border beyond 91.
pub const WIDE_MEAN_MM: f64 = 20.0;
pub const WIDE_MOST_MM: f64 = 35.0;

/// A neckline shorter than the base of the neck by more than this, mm on the neutral body, is up on
/// the neck, and tighter than it. Those of the golden garments are shorter by 1.7 at most, and the
/// base of the neck itself traced on a body, of any size and ease, by 6.7: its line cuts the corners.
pub const TIGHT_MM: f64 = 8.0;

/// The buttons a tap on the collar puts down a front that is closed, mm: those of a shirt.
pub const COLLAR_FRONT_BUTTON_MM: u8 = 12;

/// A collar of the document on its garment.
#[derive(Clone, Debug, PartialEq)]
pub struct GarmentCollar {
    pub curve: CurveId,
    /// Its fall at the centre back, as asked, mm.
    pub fall_mm: f64,
    /// Why there is no collar: the pattern is then as without it.
    pub problem: Option<CollarProblem>,
    /// Its letters as numbers: the neckline with the stand, the stand with the collar.
    pub labels: [u32; 2],
    /// The ring it is on, as [`super::bands::GarmentBand::ring`], and its girth as sewn, mm.
    pub ring: u32,
    pub sewn_mm: f64,
    /// What the stand has beyond the centre front at each end, mm.
    pub lap_mm: f64,
    /// How wide its button is, mm; none where it ends flush with the front.
    pub button_mm: Option<f64>,
    /// The free edges it is sewn to, round the neckline, as [`super::bands::GarmentBand::edges`].
    pub edges: Vec<RingEdge>,
    /// The widest margin of those edges, mm: the stand has it there too.
    pub margin_mm: f64,
    /// The neckline as a straight strip: its length and its notches.
    strip: BandPiece,
    /// The two pieces.
    pub piece: CollarPiece,
}

impl GarmentCollar {
    fn new() -> Self {
        Self {
            curve: CurveId(0),
            fall_mm: 0.0,
            problem: None,
            labels: [0; 2],
            ring: 0,
            sewn_mm: 0.0,
            lap_mm: 0.0,
            button_mm: None,
            edges: Vec::new(),
            margin_mm: BAND_ALLOWANCE_MM,
            strip: BandPiece::new(),
            piece: CollarPiece::new(),
        }
    }

    fn clear(&mut self) {
        self.problem = None;
        self.labels = [0; 2];
        (self.ring, self.sewn_mm, self.lap_mm) = (0, 0.0, 0.0);
        self.button_mm = None;
        self.edges.clear();
        self.margin_mm = BAND_ALLOWANCE_MM;
        self.strip.clear();
        self.piece.clear();
    }

    fn refuse(&mut self, why: CollarProblem) {
        self.clear();
        self.problem = Some(why);
    }

    /// The edges of the pieces it is sewn to, `(piece, edge)`, once each.
    pub fn sewn_edges(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        once_each(&self.edges)
    }

    /// The collar as it is laid on the garment worn.
    pub fn on(&self) -> CollarOn<'_> {
        CollarOn {
            edges: &self.edges,
            band: &self.strip,
            shape: &self.piece,
            button_mm: self.button_mm,
        }
    }
}

/// One of the two pieces of a collar as it is cut: half of it, twice on the fold.
#[derive(Clone, Debug, PartialEq)]
pub struct CollarCut {
    /// Index into [`CollarSet::collars`].
    pub collar: u32,
    pub part: CollarPart,
    /// "Collar stand, cut 2 on the fold...": [`CollarSet::set_names`].
    pub name: CutName,
    /// The seam line: see [`CollarPiece::outline`] for its frame, which is the same at every size
    /// from the front end on.
    pub piece: PatternPiece,
    pub cut: CutLine,
    pub marks: Vec<NotchMark>,
    centre: [Option<PrintCentre>; EDGES],
}

impl CollarCut {
    fn new() -> Self {
        let mut centre = [None; EDGES];
        centre[FOLD_EDGE] = Some(PrintCentre {
            kind: CentreKind::Fold,
            side: CentreSide::Back,
        });
        Self {
            collar: 0,
            part: CollarPart::Stand,
            name: CutName::default(),
            piece: PatternPiece::new(),
            cut: CutLine::new(),
            marks: Vec::new(),
            centre,
        }
    }

    /// The piece as the sheets, the fabric and the PDF take it. It is cut twice, which the PDF says
    /// itself.
    pub fn print(&self) -> PrintPiece<'_> {
        PrintPiece {
            piece: &self.piece,
            cut_line: &self.cut,
            notches: &self.marks,
            name: self.name.bare(),
            mirrored_pair: false,
            centre: &self.centre,
            gather: &[],
        }
    }

    /// The box it takes, in its frame.
    pub fn room(&self) -> [DVec2; 2] {
        self.cut.bbox
    }

    /// The edge on the fold of the fabric: its two ends.
    pub fn fold(&self) -> Option<[DVec2; 2]> {
        let line = &self.piece.edges.get(FOLD_EDGE)?.line;
        let line = line.start as usize..line.end as usize;
        let points = self.piece.points.get(line)?;
        Some([*points.first()?, *points.last()?])
    }

    fn make(&mut self, of: &GarmentCollar, work: &mut CollarWork) -> Result<(), AllowanceError> {
        of.piece.outline(self.part, &mut self.piece);
        let mut widths = [BAND_ALLOWANCE_MM; EDGES];
        widths[FOLD_EDGE] = 0.0;
        if self.part == CollarPart::Stand {
            widths[0] = of.margin_mm;
        }
        let allowances = Allowances {
            widths: &widths,
            centre_x: f64::NAN,
            centre: &self.centre.map(|c| c.map(|c| c.kind)),
        };
        // The margins are whole up to the corners: the ends are turned.
        let sewing = Sewing {
            legs: &[],
            free: &[false; EDGES],
        };
        cut_line_with(
            &self.piece,
            allowances,
            sewing,
            &mut work.cut,
            &mut self.cut,
        )?;
        work.notches.clear();
        let drawn = of.piece.notches(self.part).iter().filter(|n| !n.corner);
        let drawn = drawn.filter_map(|n| dart_notch(&self.piece, n.edge, n.at_mm));
        work.notches.extend(drawn);
        notch_marks(
            &self.piece,
            &widths,
            &self.cut,
            &work.notches,
            &mut self.marks,
        );
        Ok(())
    }
}

/// The buffers of [`CollarSet::resolve`] and [`CollarSet::cut`].
#[derive(Default)]
pub struct CollarWork {
    /// The ring and the base of the neck on the neutral body.
    round: Vec<DVec3>,
    base: Vec<DVec3>,
    cut: AllowanceWorkspace,
    notches: Vec<Notch>,
}

/// What [`CollarSet::resolve`] reads besides the garment.
#[derive(Clone, Copy)]
pub struct CollarsInput<'a> {
    pub asset: &'a BodyAsset,
    /// The line of the flounce of the document: its border takes no collar.
    pub flounce: Option<CurveId>,
}

/// The collars of a garment, by line.
#[derive(Clone, Debug, Default)]
pub struct CollarSet {
    /// The first `used` are the collars, by increasing line; the others wait with their buffers.
    collars: Vec<GarmentCollar>,
    used: usize,
    /// The same of the pieces, collar after collar.
    parts: Vec<CollarCut>,
    used_parts: usize,
}

/// Two sets are the same if their collars are: the pieces are cut from them.
impl PartialEq for CollarSet {
    fn eq(&self, other: &Self) -> bool {
        self.collars() == other.collars()
    }
}

/// A garment without collars.
pub(super) static NO_COLLARS: CollarSet = CollarSet {
    collars: Vec::new(),
    used: 0,
    parts: Vec::new(),
    used_parts: 0,
};

/// Whether edge `edge` of a centre front, that is closed, would take buttons.
type Buttons<'a> = &'a mut dyn FnMut(u32, u32) -> bool;

impl CollarSet {
    /// The same on the pieces turned: see `scene::nest`.
    pub(super) fn turn(&mut self, turns: &Turns) {
        for collar in &mut self.collars[..self.used] {
            super::bands::turn_ring(&mut collar.edges, turns);
            collar.strip.turn(turns);
        }
    }

    /// Every collar of the document whose line is on the table, those with a problem too.
    pub fn collars(&self) -> &[GarmentCollar] {
        &self.collars[..self.used]
    }

    /// Those that are cut.
    pub fn held(&self) -> impl Iterator<Item = &GarmentCollar> + '_ {
        self.collars().iter().filter(|c| c.problem.is_none())
    }

    /// Whether ring `ring` has a collar that holds.
    pub fn collared(&self, ring: u32) -> bool {
        self.held().any(|c| c.ring == ring)
    }

    /// The pieces to cut: of each collar the stand, then the collar.
    pub fn parts(&self) -> &[CollarCut] {
        &self.parts[..self.used_parts]
    }

    pub fn is_empty(&self) -> bool {
        self.used == 0
    }

    /// Empties it, keeping the buffers.
    pub fn clear(&mut self) {
        self.used = 0;
        self.used_parts = 0;
    }

    /// Finds the collars `asked`, line and fall, of a garment that `work` has read. Not cut yet:
    /// [`CollarSet::cut`].
    pub(super) fn resolve(
        &mut self,
        asked: impl Iterator<Item = (CurveId, f64)>,
        input: &BandsInput<'_>,
        on: &CollarsInput<'_>,
        (work, own_work): (&BandWork, &mut CollarWork),
    ) {
        self.clear();
        if input.pieces.is_empty() || work.rings.missing > 0 {
            return;
        }
        let _span = tracing::trace_span!("collars").entered();
        for (curve, fall_mm) in asked {
            if self.used == self.collars.len() {
                self.collars.push(GarmentCollar::new());
            }
            let (before, rest) = self.collars.split_at_mut(self.used);
            let own = &mut rest[0];
            own.clear();
            (own.curve, own.fall_mm) = (curve, fall_mm);
            let mut taken = before.iter().filter(|c| c.problem.is_none());
            let taken = |ring: u32| taken.any(|c| c.ring == ring);
            match find(input, on, taken, (work, own_work), own, None) {
                None => continue,
                Some(Err(why)) => own.refuse(why),
                Some(Ok(_)) => {}
            }
            self.used += 1;
        }
    }

    /// What a tap that puts a collar `fall_mm` high on the line `curve` would do; `None` if it is no
    /// neckline. With it the ring it would be on, if it would hold. `buttons`: whether an edge of the
    /// centre front would take [`COLLAR_FRONT_BUTTON_MM`].
    pub(super) fn first(
        &mut self,
        (curve, fall_mm): (CurveId, f64),
        input: &BandsInput<'_>,
        on: &CollarsInput<'_>,
        (work, own_work): (&BandWork, &mut CollarWork),
        buttons: Buttons<'_>,
    ) -> Option<(CollarChip, Option<u32>)> {
        self.clear();
        if input.pieces.is_empty() || work.rings.missing > 0 {
            return None;
        }
        if self.collars.is_empty() {
            self.collars.push(GarmentCollar::new());
        }
        let own = &mut self.collars[0];
        own.clear();
        (own.curve, own.fall_mm) = (curve, fall_mm);
        let of = find(input, on, |_| false, (work, own_work), own, Some(buttons))?;
        let (adds_buttons, problem) = match of {
            Ok(adds) => (adds, None),
            Err(CollarProblem::NotNeckline) => return None,
            Err(why) => (false, Some(why)),
        };
        let chip = CollarChip {
            curve,
            adds_buttons,
            problem,
            zip_mm: None,
        };
        Some((chip, problem.is_none().then_some(own.ring)))
    }

    /// Gives every stand the widest margin of the edges it is sewn to, `of` a piece and its edge, so
    /// that the two cut edges lie one on the other. Before [`CollarSet::cut`].
    pub(super) fn set_margins(&mut self, of: impl Fn(u32, u32) -> Option<f64>) {
        for own in &mut self.collars[..self.used] {
            let all = own.sewn_edges().filter_map(|(piece, edge)| of(piece, edge));
            if let Some(widest) = all.reduce(f64::max) {
                own.margin_mm = widest;
            }
        }
    }

    /// Gives the collars their letters, from `first` on. Before [`CollarSet::cut`].
    pub(super) fn set_labels(&mut self, first: u32) {
        let all = self.collars[..self.used].iter_mut();
        let held = all.filter(|c| c.problem.is_none());
        for (label, own) in (first..).step_by(COLLAR_PARTS).zip(held) {
            own.labels = [label, label.saturating_add(1)];
        }
    }

    /// Cuts the pieces. A collar with one that has no cut line is refused: never a wrong piece.
    pub(super) fn cut(&mut self, work: &mut CollarWork) {
        self.used_parts = 0;
        for (k, own) in (0..).zip(&mut self.collars[..self.used]) {
            if own.problem.is_some() {
                continue;
            }
            let first = self.used_parts;
            for part in [CollarPart::Stand, CollarPart::Fall] {
                if self.used_parts == self.parts.len() {
                    self.parts.push(CollarCut::new());
                }
                let cut = &mut self.parts[self.used_parts];
                (cut.collar, cut.part) = (k, part);
                if let Err(err) = cut.make(own, work) {
                    tracing::debug!(%err, curve = own.curve.0, "a collar has no cut line");
                    own.refuse(CollarProblem::Shape);
                    self.used_parts = first;
                    break;
                }
                self.used_parts += 1;
            }
        }
    }

    /// Writes the names of the pieces.
    pub(super) fn set_names(&mut self, lang: Lang) {
        for cut in &mut self.parts[..self.used_parts] {
            let piece = match cut.part {
                CollarPart::Stand => DerivedPiece::CollarStand,
                CollarPart::Fall => DerivedPiece::Collar,
            };
            cut.name.write(piece, |_| {}, lang);
        }
    }
}

/// Finds the neckline of `own`, of which the line and the fall are set, and cuts its two pieces;
/// whether its front is closed and needs `buttons`, which are asked for only where given. `None`: the
/// line is not on the table.
fn find(
    input: &BandsInput<'_>,
    on: &CollarsInput<'_>,
    mut taken: impl FnMut(u32) -> bool,
    (work, own_work): (&BandWork, &mut CollarWork),
    own: &mut GarmentCollar,
    mut buttons: Option<Buttons<'_>>,
) -> Option<Result<bool, CollarProblem>> {
    let runs = |curve: CurveId, piece: u32, edge: u32| {
        let body = input.bodies.get(piece as usize);
        body.is_some_and(|b| runs_along(b.mesh, edge, curve.0).is_some())
    };
    let curve = own.curve;
    let mut why = None;
    for ring in 0..work.rings.rings.len() {
        let edges = work.rings.edges_of(ring);
        if !edges.iter().any(|e| runs(curve, e.piece, e.edge)) {
            continue;
        }
        let neck = if input.mirror && work.rings.rings[ring].closed {
            Neck::read(input, on.asset, edges, own_work)
        } else {
            None
        };
        let Some(neck) = neck else {
            why.get_or_insert(CollarProblem::NotNeckline);
            continue;
        };
        // The garment has one neckline at most: what is said of it is the answer.
        let flounced = |on: CurveId| edges.iter().any(|e| runs(on, e.piece, e.edge));
        if taken(small(ring)) {
            return Some(Err(CollarProblem::Taken));
        }
        if on.flounce.is_some_and(flounced) {
            return Some(Err(CollarProblem::Flounce));
        }
        if let Some(why) = neck.problem() {
            return Some(Err(why));
        }
        return Some(on_neckline(input, work, ring, own, buttons.take()));
    }
    let sewn = || {
        let mut sides = input.table.seams.iter().flat_map(|s| s.sides);
        sides.any(|s| runs(curve, s.piece, s.edge))
    };
    why.or_else(|| sewn().then_some(CollarProblem::NotNeckline))
        .map(Err)
}

/// Cuts `own` for the neckline `ring`. Whether its front needs `buttons`.
fn on_neckline(
    input: &BandsInput<'_>,
    work: &BandWork,
    ring: usize,
    own: &mut GarmentCollar,
    buttons: Option<Buttons<'_>>,
) -> Result<bool, CollarProblem> {
    let at_front = |curve: CurveId| curve == CurveId::CENTRE_FRONT;
    let all = || work.openings_on(ring);
    let front = all().filter(|o| at_front(o.start.curve));
    let front = front.reduce(|a, b| if b.start.before(&a.start) { b } else { a });
    let elsewhere = |chosen: bool| {
        let mut other = all().filter(|o| !at_front(o.start.curve));
        other.any(|o| !chosen || o.start.kind != StartKind::Found)
    };
    if elsewhere(front.is_none()) {
        return Err(CollarProblem::NotFront);
    }
    let edges = work.rings.edges_of(ring);
    let (corner, lap_mm, button_mm, adds) = if let Some(front) = front {
        let lap = lap_beside(input, front);
        // The strip takes no more; a lap that is cut a hair wider is eased in.
        let lap_mm = lap.map_or(0.0, |l| l.top_mm.min(BAND_OVERLAP_MM));
        let button = lap.map(|l| l.button_mm.min(COLLAR_BUTTON_MAX_MM).min(2.0 * lap_mm));
        (front.corner, lap_mm, button, false)
    } else {
        let buttons = buttons.ok_or(CollarProblem::Closed)?;
        let (corner, edge) = front_end(input, work, ring).ok_or(CollarProblem::Buttons)?;
        if !buttons(corner.piece, edge) {
            return Err(CollarProblem::Buttons);
        }
        let mm = f64::from(COLLAR_FRONT_BUTTON_MM);
        (corner, mou_pattern::lap::lap_mm(mm), Some(mm), true)
    };
    let of = BandInput {
        table: input.table,
        pieces: input.pieces,
        sides: input.sides,
        unopened: input.unopened,
        rings: &work.rings,
        ring,
    };
    let spec = BandSpec {
        height_mm: STAND_MM,
        opening: Some(corner),
        around: Some(true),
        lap_mm,
        ..BandSpec::default()
    };
    let none = |err: &dyn std::fmt::Display, why| {
        tracing::debug!(%err, "a neckline has no collar");
        why
    };
    waistband(&of, &spec, &mut own.strip).map_err(|err| none(&err, CollarProblem::Shape))?;
    let two = CollarInput {
        band: &own.strip,
        fall_mm: own.fall_mm,
        button_mm,
    };
    collar(&two, &mut own.piece).map_err(|err| {
        let why = match err {
            CollarError::Short => CollarProblem::Short,
            CollarError::Spec | CollarError::Shape => CollarProblem::Shape,
        };
        none(&err, why)
    })?;
    own.ring = small(ring);
    own.sewn_mm = own.piece.ring_mm;
    (own.lap_mm, own.button_mm) = (lap_mm, button_mm);
    own.edges.extend_from_slice(edges);
    Ok(adds)
}

/// Where the neckline `ring` meets the centre front, that is closed: the corner there, and the edge
/// along the centre.
fn front_end(input: &BandsInput<'_>, work: &BandWork, ring: usize) -> Option<(BandCorner, u32)> {
    let mut ends = work.rings.edges_of(ring).iter().flat_map(|e| {
        let sides = input.sides.get(e.piece as usize).copied().unwrap_or(&[]);
        let count = small(sides.len()).max(1);
        let beside = [
            ((e.edge + count - 1) % count, e.edge),
            ((e.edge + 1) % count, (e.edge + 1) % count),
        ];
        let front = move |(edge, _): &(u32, u32)| {
            sides.get(*edge as usize) == Some(&Some(CentreSide::Front))
        };
        beside.into_iter().filter(front).map(|(edge, corner)| {
            let (piece, place) = (e.piece, Place::default());
            let at = BandCorner {
                piece,
                corner,
                place,
            };
            (at, edge)
        })
    });
    let on_ring = |at: &BandCorner| {
        let (piece, corner) = (at.piece as usize, at.corner as usize);
        work.rings.through(piece, corner, at.place) == Some(ring)
    };
    ends.find(|(at, _)| on_ring(at))
}

/// A neckline against the base of the neck, mm on the neutral body.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Neck {
    /// How long the two are.
    long: f64,
    base: f64,
    /// How far from the base the neckline is, on the average and at the most.
    mean: f64,
    most: f64,
}

impl Neck {
    /// `None` if the ring of `edges` does not go round the neck alone.
    fn read(
        input: &BandsInput<'_>,
        asset: &BodyAsset,
        edges: &[RingEdge],
        work: &mut CollarWork,
    ) -> Option<Self> {
        let CollarWork { round, base, .. } = work;
        round.clear();
        for e in edges {
            let mesh = input.bodies.get(e.piece as usize)?.mesh;
            let arc = &mesh.rim_arcs.get(e.edge as usize)?.rim;
            // The last point of an edge is the first of the next.
            for k in arc.start..arc.end {
                let k = if e.reversed {
                    arc.start + arc.end - k
                } else {
                    k
                };
                let v = *mesh.rim.get(k as usize % mesh.rim.len())?;
                let p = neutral(input, asset, e.piece, v)?;
                let x = if e.place.across() { -p.x } else { p.x };
                round.push(DVec3::new(x, p.y, p.z));
            }
        }
        let line = asset.refs.line(RefLineKey::NeckBase)?;
        base.clear();
        let at = |p: &mou_mesh::PathPoint| p.position_f64(&asset.topology, &asset.neutral);
        base.extend(line.points.iter().map(at));
        let height = |key: LandmarkKey| {
            let at = asset.refs.landmark(key)?;
            Some(f64::from(at.position(&asset.topology, &asset.neutral).y))
        };
        let [arm, shoulder] = [
            height(LandmarkKey::UnderarmL)?,
            height(LandmarkKey::ShoulderL)?,
        ];
        if !round_the_neck(round, base, f64::midpoint(arm, shoulder)) {
            return None;
        }
        let (mut long, mut sum, mut most) = (0.0, 0.0, 0.0_f64);
        for (a, b) in sides_of(round) {
            let (len, away) = (a.distance(b), away(a.midpoint(b), base));
            long += len;
            sum += len * away;
            most = most.max(away);
        }
        let of = Self {
            long,
            base: sides_of(base).map(|(a, b)| a.distance(b)).sum(),
            mean: sum / long,
            most,
        };
        (long > 0.0 && of.mean.is_finite() && of.base.is_finite()).then_some(of)
    }

    /// Tight before wide: up on the neck it is far from the base too.
    fn problem(&self) -> Option<CollarProblem> {
        if self.long < self.base - TIGHT_MM {
            Some(CollarProblem::Tight)
        } else if self.mean > WIDE_MEAN_MM || self.most > WIDE_MOST_MM {
            Some(CollarProblem::Wide)
        } else {
            None
        }
    }
}

/// The sides of a closed line.
fn sides_of(line: &[DVec3]) -> impl Iterator<Item = (DVec3, DVec3)> + '_ {
    let next = line.iter().cycle().skip(1);
    line.iter().zip(next).map(|(a, b)| (*a, *b))
}

/// How far `p` is from the closed line `line`.
fn away(p: DVec3, line: &[DVec3]) -> f64 {
    let to = sides_of(line).map(|(a, b)| {
        let along = b - a;
        let share = (p - a).dot(along) / along.length_squared().max(f64::MIN_POSITIVE);
        p.distance_squared(a + along * share.clamp(0.0, 1.0))
    });
    to.fold(f64::INFINITY, f64::min).sqrt()
}

/// Whether the closed line `ring` goes round the neck and round nothing else: seen from the side of
/// the body, across the middle of the neck, it passes once more on one side than back on each, and
/// always over the shoulder, higher than `above`. The top of a garment without shoulders passes under
/// the arms, an armhole on one side alone.
fn round_the_neck(ring: &[DVec3], base: &[DVec3], above: f64) -> bool {
    if base.is_empty() {
        return false;
    }
    #[expect(clippy::cast_precision_loss, reason = "a hundred points")]
    let middle = base.iter().map(|p| p.z).sum::<f64>() / base.len() as f64;
    let (mut odd, mut high) = ([false; 2], true);
    for (a, b) in sides_of(ring) {
        if (a.z < middle) != (b.z < middle) {
            let at = a.lerp(b, (middle - a.z) / (b.z - a.z));
            let side = usize::from(at.x > 0.0);
            odd[side] = !odd[side];
            high &= at.y > above;
        }
    }
    high && odd == [true; 2]
}

/// The collars of `set` for the PDF.
pub(crate) fn print_collars(set: &CollarSet) -> Collars {
    let notches = |c: &GarmentCollar, part: CollarPart| {
        let all = c.piece.notches(part).iter();
        let note = all.map(|n| CollarNotch {
            edge: n.edge,
            at_mm: n.at_mm,
            corner: n.corner,
            meets: meets(n.mark),
        });
        note.collect()
    };
    let note = |c: &GarmentCollar| CollarNote {
        id: c.curve.0,
        labels: c.labels,
        sewn_mm: c.sewn_mm,
        lap_mm: c.lap_mm,
        fall_mm: c.fall_mm,
        button_mm: c.button_mm,
        stand_top: STAND_TOP,
        notches: [CollarPart::Stand, CollarPart::Fall].map(|part| notches(c, part)),
        hole: c.piece.hole(),
        button: c.piece.button(),
        edges: c.sewn_edges().collect(),
        refused: c.problem.map(|why| match why {
            CollarProblem::NotNeckline => CollarRefusal::NotNeckline,
            CollarProblem::Taken => CollarRefusal::Taken,
            CollarProblem::NotFront => CollarRefusal::NotFront,
            // The second is only said before the tap, of a front that is closed.
            CollarProblem::Closed | CollarProblem::ShutOut => CollarRefusal::Closed,
            CollarProblem::Buttons => CollarRefusal::Buttons,
            CollarProblem::Wide => CollarRefusal::Wide,
            CollarProblem::Tight => CollarRefusal::Tight,
            CollarProblem::Short => CollarRefusal::Short,
            CollarProblem::Flounce => CollarRefusal::Flounce,
            CollarProblem::Shape => CollarRefusal::Shape,
        }),
    };
    Collars {
        collars: set.collars().iter().map(note).collect(),
    }
}
