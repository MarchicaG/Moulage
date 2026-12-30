//! The laps of the buttoned centres (M8, `docs/plans/M8-bottoni.md`): for every piece with a centre
//! of the kind [`Buttons`](crate::CentreKind::Buttons), the strip beyond the centre, its cut line,
//! the row of buttons and the facing. The outline of the piece stays at the centre: seams, rings
//! and simulation read it as an open one.
//!
//! The stage that finds them is in `pattern/laps.rs`: here is what it finds.

use glam::DVec2;
use mou_io::lang::{DerivedPiece, Lang};
use mou_io::pdf::{LapNote, LapRefusal, Laps};
use mou_pattern::allowance::{CutLine, NotchMark};
use mou_pattern::lap::{Lap, LapError, lap_mm};
use mou_pattern::outline::PatternPiece;
use mou_pattern::seams::Notch;
use mou_pattern::sheet::{CentreSide, PrintPiece};
use mou_pattern::turn::Turns;

use super::facings::FacingSet;
use super::names::CutName;
use crate::update::LapProblem;

/// How far beyond the centre a buttonhole starts, mm: the button pulls towards the edge.
pub(super) const HOLE_PAST_MM: f64 = 3.0;

/// The laps of the garment, and their facings.
#[derive(Clone, Debug, Default)]
pub struct LapSet {
    /// The first `used` are the laps; the others wait with their buffers. So `parts`.
    laps: Vec<GarmentLap>,
    used: usize,
    parts: Vec<LapFacingCut>,
    used_parts: usize,
    /// The parts of the facings of the borders glued to one of `parts`: `(facing, part)`, sorted.
    pub(super) merged: Vec<[u32; 2]>,
}

/// The lap of a piece along its buttoned centre.
#[derive(Clone, Debug, PartialEq)]
pub struct GarmentLap {
    /// The piece, as in the seam table, and its edge along the centre.
    pub piece: u32,
    pub edge: u32,
    pub side: CentreSide,
    /// The diameter of the buttons, mm.
    pub button_mm: f64,
    /// The first lap, an index in [`LapSet::laps`], of the row of buttons this one is in: the
    /// centres that go on one below the other. They hold or are refused together.
    pub row: u32,
    /// The outline goes down along the edge.
    pub downward: bool,
    pub lap: Lap,
    /// The buttons, mm along the edge from its upper end, from the top down.
    pub buttons_mm: Vec<f64>,
    /// The buttonholes, from the end inside the piece to the one beyond the centre, and the
    /// middles of the buttons, one for each of `buttons_mm`, in the frame of the piece.
    pub holes: Vec<[DVec2; 2]>,
    pub buttons: Vec<DVec2>,
    /// The seams, as in the seam table, that take the upper and the lower end of the lap: there
    /// the row of buttons stops, and the two fronts are sewn one over the other. `None` at an end
    /// that is a border, or where the row goes on. Beyond such a seam the centre is sewn or on the
    /// fold: where it is open there is no lap ([`LapProblem::Beyond`]).
    pub caught: [Option<u32>; 2],
    /// Why there is no lap: the rest says nothing.
    pub problem: Option<LapProblem>,
    /// The letter of its facing.
    pub label: u32,
}

/// The facing of a lap, cut in a pair, in the frame of its piece.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LapFacingCut {
    /// Index in [`LapSet::laps`].
    pub lap: u32,
    /// "Button facing – Front, cut 2 + 2 in fusible interfacing": [`LapSet::set_names`].
    pub name: CutName,
    /// The seam line: edge 0 is the one sewn to the border of the lap.
    pub piece: PatternPiece,
    pub cut: CutLine,
    /// The notches drawn on the cut line: where the darts of the border meet a facing glued to it.
    pub marks: Vec<NotchMark>,
    /// The buffer they are made from.
    pub(super) notches: Vec<Notch>,
}

impl LapFacingCut {
    /// The facing as the sheets, the fabric and the PDF take it.
    pub fn print(&self) -> PrintPiece<'_> {
        PrintPiece {
            piece: &self.piece,
            cut_line: &self.cut,
            notches: &self.marks,
            name: self.name.bare(),
            mirrored_pair: true,
            centre: &[],
            gather: &[],
        }
    }

    /// The box it takes, in its frame.
    pub fn room(&self) -> [DVec2; 2] {
        self.cut.bbox
    }
}

impl GarmentLap {
    fn new() -> Self {
        Self {
            piece: 0,
            edge: 0,
            side: CentreSide::Front,
            button_mm: 0.0,
            row: 0,
            downward: true,
            lap: Lap::new(),
            buttons_mm: Vec::new(),
            holes: Vec::new(),
            buttons: Vec::new(),
            caught: [None; 2],
            problem: None,
            label: 0,
        }
    }

    /// How long its upper end is, from the centre to its border, mm; of one planned and not cut, as a
    /// trial leaves it, as if it ended square.
    pub(super) fn top_mm(&self) -> f64 {
        let [_, from, to] = self.lap.turns.map(|k| k as usize);
        let strip = self.lap.strip.as_slice();
        if strip.is_empty() {
            return lap_mm(self.button_mm);
        }
        // The strip goes up the centre of an outline that comes down it.
        let end = if self.downward {
            strip.get(self.lap.turns[0] as usize..=from)
        } else {
            strip.get(to..)
        };
        let sides = end.unwrap_or(&[]).windows(2);
        sides.map(|s| s[0].distance(s[1])).sum()
    }

    /// Refused: nothing of it is left.
    pub(super) fn refuse(&mut self, why: LapProblem) {
        self.problem = Some(why);
        self.lap.clear();
        self.buttons_mm.clear();
        self.holes.clear();
        self.buttons.clear();
        self.caught = [None; 2];
        self.label = 0;
    }
}

impl LapSet {
    /// The same on the pieces turned: see `scene::nest`.
    pub(super) fn turn(&mut self, turns: &Turns) {
        for lap in self.laps_mut() {
            turns.set(lap.piece, &mut lap.edge);
        }
    }

    /// The buttoned centres, piece after piece, those without a lap included.
    pub fn laps(&self) -> &[GarmentLap] {
        &self.laps[..self.used]
    }

    pub(super) fn laps_mut(&mut self) -> &mut [GarmentLap] {
        &mut self.laps[..self.used]
    }

    /// Those that hold.
    pub fn held(&self) -> impl Iterator<Item = &GarmentLap> + Clone + '_ {
        self.laps().iter().filter(|l| l.problem.is_none())
    }

    /// How far from edge `edge` of `piece` its facing goes into the piece, mm; `None` where there
    /// is no lap.
    pub fn facing_in(&self, piece: u32, edge: u32) -> Option<f64> {
        let mut held = self.held();
        let lap = held.find(|l| (l.piece, l.edge) == (piece, edge))?;
        Some(lap.lap.facing_in_mm)
    }

    /// The facings to cut, one for each lap that holds, in their order.
    pub fn parts(&self) -> &[LapFacingCut] {
        &self.parts[..self.used_parts]
    }

    /// Whether part `part` of the facing `facing` of a border is glued to one of
    /// [`parts`](Self::parts), and is not cut by itself.
    pub fn merged(&self, facing: u32, part: u32) -> bool {
        self.merged.binary_search(&[facing, part]).is_ok()
    }

    /// Empties it, keeping the buffers.
    pub(super) fn clear(&mut self) {
        self.used = 0;
        self.clear_parts();
    }

    pub(super) fn clear_parts(&mut self) {
        self.used_parts = 0;
        self.merged.clear();
    }

    /// One more lap, blank but for its buffers.
    pub(super) fn push(&mut self) -> &mut GarmentLap {
        if self.used == self.laps.len() {
            self.laps.push(GarmentLap::new());
        }
        self.used += 1;
        let lap = &mut self.laps[self.used - 1];
        lap.refuse(LapProblem::Shape);
        lap.problem = None;
        lap
    }

    /// One more facing, blank but for its buffers, with the laps and what is glued.
    pub(super) fn push_part(&mut self) -> (&mut LapFacingCut, &[GarmentLap], &mut Vec<[u32; 2]>) {
        if self.used_parts == self.parts.len() {
            self.parts.push(LapFacingCut::default());
        }
        self.used_parts += 1;
        (
            &mut self.parts[self.used_parts - 1],
            &self.laps[..self.used],
            &mut self.merged,
        )
    }

    /// Writes the names of the facings; `of` writes that of a piece of the garment at the end of
    /// the string it is given.
    pub(super) fn set_names(&mut self, of: impl Fn(u32, &mut String), lang: Lang) {
        let laps = &self.laps;
        for cut in &mut self.parts[..self.used_parts] {
            let lap = &laps[cut.lap as usize];
            let piece = match lap.side {
                CentreSide::Front => DerivedPiece::FrontFacing,
                CentreSide::Back => DerivedPiece::BackFacing,
            };
            cut.name.write(piece, |out| of(lap.piece, out), lang);
        }
    }
}

/// Whether two sets are the same, but for the names, which are written with the view.
impl PartialEq for LapSet {
    fn eq(&self, other: &Self) -> bool {
        let part = |(a, b): (&LapFacingCut, &LapFacingCut)| {
            (a.lap, &a.piece, &a.cut, &a.marks) == (b.lap, &b.piece, &b.cut, &b.marks)
        };
        self.laps() == other.laps()
            && self.used_parts == other.used_parts
            && self.parts().iter().zip(other.parts()).all(part)
            && self.merged == other.merged
    }
}

impl From<LapError> for LapProblem {
    fn from(err: LapError) -> Self {
        match err {
            LapError::Bent => Self::Bent,
            LapError::Shape => Self::Shape,
            LapError::Short => Self::Short,
        }
    }
}

/// The laps for the PDF. Not those of a centre under the crotch: it is a seam as the others there.
/// `facings`: those of the borders, whose parts may be cut in one with those of the laps.
pub(crate) fn print_laps(set: &LapSet, facings: &FacingSet) -> Laps {
    let buttoned = |piece: u32, edge: u32| set.held().any(|l| (l.piece, l.edge) == (piece, edge));
    let note = |l: &GarmentLap| LapNote {
        piece: l.piece,
        edge: l.edge,
        back: l.side == CentreSide::Back,
        label: l.label,
        lap_mm: lap_mm(l.button_mm),
        button_mm: l.button_mm,
        lap_edge: l.lap.edge,
        holes: l.holes.clone(),
        buttons: l.buttons.clone(),
        caught: l.caught,
        faced: facings.beyond((l.piece, l.edge), buttoned),
        refused: l.problem.map(|p| match p {
            LapProblem::Short => LapRefusal::Short,
            LapProblem::Bent | LapProblem::Crotch => LapRefusal::Bent,
            LapProblem::Shape => LapRefusal::Shape,
            LapProblem::Closure => LapRefusal::Closure,
            LapProblem::Beyond => LapRefusal::Beyond,
        }),
    };
    let open = |l: &&GarmentLap| l.problem != Some(LapProblem::Crotch);
    Laps {
        laps: set.laps().iter().filter(open).map(note).collect(),
    }
}
