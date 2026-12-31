//! The cuff in the engine (M10, `docs/plans/M10-colletto.md`, "Polsino"):
//! [`Command::SetCuff`](crate::Command::SetCuff). The finished sleeve ends where it was drawn, cuff
//! included: when the gesture ends the line of its end goes up the arm by the height of the cuff, in
//! the same step of undo; it follows the height and comes back down with the cuff ([`ArmShift`]).
//! While the height is dragged the cuff alone changes: moving the line cuts the sleeve again, and the
//! garment worn is made anew.
//!
//! A cuff whose line has not gone up is never kept, in a file or in a step of undo: so where the line
//! was drawn is always the height of the cuff under where it is, with no field in the file. The height
//! goes no further than the room there is up the sleeve, and where not even the lowest cuff has room
//! none is put ([`CuffChip::most_mm`]). Anything that would leave a drag half way first ends it
//! ([`Engine::settle_cuff`]). The exact place is kept here for the session.
//!
//! An end with an elastic in its hem takes no cuff: it is not offered there, and the command does
//! nothing until the elastic is taken off, which may be in the same step.
//!
//! A sleeve that was let down past its line is as long as that: the cuff takes its height off the
//! lengthening first, and only for what is left does the line go up. So on a file opened again a cuff
//! with a lengthening under its line goes back into it, and the sleeve ends in the same place.
//!
//! A tap never leaves a cuff that does not hold, nor a hand that no more goes through: what is known on
//! the garment as it is refuses before ([`CuffChip::problem`]), and since the line moves the garment is
//! looked at again once it is cut; a cuff that does not keep the word is taken back whole.

use super::zip::ChipKey;
use super::{Engine, Scene};
use crate::bands::{
    BAND_STEP_MM, CUFF_DEFAULT_MM, CUFF_HEIGHT_MAX_MM, CUFF_HEIGHT_MIN_MM, stepped_cuff,
    validate_cuff,
};
use crate::command::Mode;
use crate::edit::{Edit, EditLabel, GestureId};
use crate::event::RejectReason;
use crate::lines::{Anchor, CurveId, CurveRef, Lines, NodeId};
use crate::pieces::{PieceId, Pieces};
use crate::scene::arm_shift::{ArmShift, Around, Places};
use crate::scene::entry::Verdict;
use crate::scene::pattern::Put;
use crate::update::{CuffChip, CuffProblem, SelectionView};

/// Ends remembered at most: the oldest gives way.
const DRAWN_MAX: usize = 64;

/// A seed goes this far above the end that passes it, mm.
const SEED_CLEAR_MM: f32 = 15.0;

/// An end of a sleeve with a cuff `mm` high: where it was drawn, and where the cuff put it.
struct Drawn {
    curve: CurveId,
    mm: f64,
    /// The body it was put there on ([`BodyScene::revision`](crate::scene::body::BodyScene)).
    body: u32,
    home: Places,
    placed: Places,
    /// How much of the cuff came off the lengthening of the end, mm.
    taken: f64,
}

/// A cuff a tap put, to look at once the garment is cut with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CuffStep {
    curve: CurveId,
    gesture: GestureId,
    /// [`History::step`](crate::History::step) of the tap.
    step: u32,
    /// The garment could be put on before.
    worn: bool,
}

/// A tap for a cuff that was taken back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CuffRefused {
    curve: CurveId,
    /// [`History::step`](crate::History::step): the document it is so in.
    step: u32,
    why: CuffProblem,
}

/// A cuff whose gesture goes on: its line has not moved yet.
struct Open {
    curve: CurveId,
    gesture: GestureId,
    /// The state of the document it left ([`History::step`](crate::History::step)).
    step: u32,
    /// The height when the gesture began, the one the line is at.
    before: Option<f64>,
    /// The most there is room for, mm.
    most: Option<f64>,
    /// The garment could be put on then.
    worn: bool,
}

/// What the end of a sleeve is moved in.
type Doc<'a> = (&'a Scene, &'a Lines, &'a Pieces);

/// The ends of the sleeves with a cuff in this session, and the buffers to move them.
#[derive(Default)]
pub(super) struct CuffLines {
    shift: ArmShift,
    list: Vec<Drawn>,
    open: Option<Open>,
    /// The lines of the end looked at.
    end: Vec<CurveId>,
    /// Its nodes, `nodes` of them, and then the others of the seams that reach it: as they are, as
    /// drawn, and as the cuff puts them.
    nodes: usize,
    now: Places,
    home: Places,
    placed: Places,
    /// The seeds of the pieces the end passes, where they go.
    seeds: Vec<(PieceId, Anchor)>,
    /// How far every line of the end is let down, mm, and how much of the cuff on it now came off that.
    drop: f64,
    taken: f64,
    /// What the garment as it is says of a cuff, for the chip.
    tried: Option<(ChipKey, Option<CuffProblem>)>,
}

impl CuffLines {
    /// Finds in `home` where the end was drawn, with a cuff `before` high on it now. `true` if this
    /// session knows it.
    fn find_home(
        &mut self,
        curve: CurveId,
        before: Option<f64>,
        scene: &Scene,
        lines: &Lines,
    ) -> bool {
        self.taken = 0.0;
        let Some(mm) = before else {
            self.home.clone_from(&self.now);
            return true;
        };
        // The end may be of other lines by now, where a seam was dragged off it.
        let of_end = self.now.get(..self.nodes).unwrap_or_default();
        let mut known = self.list.iter().rev();
        let known = known.find(|d| d.is_now(curve, mm, lines) && d.is_of(of_end));
        if let Some(known) = known {
            self.home.clone_from(&known.home);
            self.taken = known.taken;
            return true;
        }
        if self.drop > 0.0 {
            self.home.clone_from(&self.now);
            self.taken = mm;
            return false;
        }
        let around = Around {
            body: &scene.body,
            lines,
            curves: &scene.curves,
            end: &self.end,
            nodes: self.nodes,
        };
        let (now, home) = (&self.now, &mut self.home);
        // Under a line dragged by hand to the wrist there is no arm: it stays.
        if !self.shift.shift(around, now, -mm, home) {
            home.clone_from(now);
        }
        false
    }

    /// Puts in `placed` where a cuff `mm` high puts the end drawn at `home`, and in `seeds` the pieces
    /// that go with it. `false`, with both of no use, if there is no room.
    fn raise_home(&mut self, mm: f64, (scene, lines, pieces): Doc<'_>) -> bool {
        self.seeds.clear();
        let up = mm - self.off_drop(mm);
        if up <= 0.0 {
            self.placed.clone_from(&self.home);
            return true;
        }
        let around = Around {
            body: &scene.body,
            lines,
            curves: &scene.curves,
            end: &self.end,
            nodes: self.nodes,
        };
        let (shift, seeds) = (&mut self.shift, &mut self.seeds);
        shift.raise(around, &self.home, up, &mut self.placed)
            && clear_seeds(
                shift,
                around,
                (&self.home, &self.placed),
                mm,
                (scene, pieces),
                seeds,
            )
    }

    /// How much of a cuff `mm` high comes off the lengthening of the end drawn.
    fn off_drop(&self, mm: f64) -> f64 {
        mm.min(self.drop + self.taken)
    }

    /// The highest cuff there is room for on the end drawn at `home`, mm; `None` if there is none for
    /// the lowest. The higher it is the more is in the way, so it is found by halves.
    fn room(&mut self, doc: Doc<'_>) -> Option<f64> {
        if self.nodes == 0 || !self.raise_home(CUFF_HEIGHT_MIN_MM, doc) {
            return None;
        }
        if self.raise_home(CUFF_HEIGHT_MAX_MM, doc) {
            return Some(CUFF_HEIGHT_MAX_MM);
        }
        let (mut fits, mut not) = (CUFF_HEIGHT_MIN_MM, CUFF_HEIGHT_MAX_MM);
        while not - fits > BAND_STEP_MM {
            let mm = stepped_cuff(f64::midpoint(fits, not));
            if self.raise_home(mm, doc) {
                fits = mm;
            } else {
                not = mm;
            }
        }
        Some(fits)
    }

    /// Finds in `placed` where a cuff `after` high puts the end, with one `before` high on it now, and
    /// in `seeds` the pieces that go with it. `false` if there is no room.
    fn place(
        &mut self,
        curve: CurveId,
        (before, after): (Option<f64>, Option<f64>),
        doc: Doc<'_>,
    ) -> bool {
        let (scene, lines, _) = doc;
        let body = scene.body.revision();
        let known = self.find_home(curve, before, scene, lines);
        if let Some(mm) = before.filter(|_| !known) {
            // An undo that comes back to this height finds the end known.
            self.list.push(Drawn {
                curve,
                mm,
                body,
                home: self.home.clone(),
                placed: self.now.clone(),
                taken: self.taken,
            });
        }
        self.seeds.clear();
        if let Some(mm) = after {
            if !self.raise_home(mm, doc) {
                return false;
            }
            // Where this session put it before, to the bit.
            let taken = self.off_drop(mm);
            let same = |d: &&Drawn| {
                let as_much = d.taken.to_bits() == taken.to_bits();
                d.is(curve, mm) && d.body == body && as_much && d.home == self.home
            };
            if let Some(same) = self.list.iter().find(same) {
                self.placed.clone_from(&same.placed);
            }
            self.list.push(Drawn {
                curve,
                mm,
                body,
                home: self.home.clone(),
                placed: self.placed.clone(),
                taken,
            });
        } else {
            self.placed.clone_from(&self.home);
        }
        let old = self.list.len().saturating_sub(DRAWN_MAX);
        self.list.drain(..old);
        true
    }
}

impl Drawn {
    fn is(&self, curve: CurveId, mm: f64) -> bool {
        self.curve == curve && self.mm.to_bits() == mm.to_bits()
    }

    /// Whether the end drawn has the nodes `of_end`, before those of the seams.
    fn is_of(&self, of_end: &[(NodeId, Anchor)]) -> bool {
        let own = self.home.get(..of_end.len());
        own.is_some_and(|own| {
            let mut ids = own.iter().map(|(id, _)| id);
            ids.all(|id| of_end.iter().any(|(of, _)| of == id))
        })
    }

    /// Whether the end of `curve`, with a cuff `mm` high, is in `lines` where this session put it.
    fn is_now(&self, curve: CurveId, mm: f64, lines: &Lines) -> bool {
        self.is(curve, mm)
            && !self.placed.is_empty()
            && (self.placed.iter()).all(|&(id, at)| lines.node(id) == Some(at))
    }
}

impl Engine {
    /// [`Command::SetCuff`](crate::Command::SetCuff): the cuff alone, until [`Engine::end_cuff`].
    #[inline(never)]
    pub(super) fn set_cuff(&mut self, curve: CurveId, mm: Option<f64>, gesture: GestureId) {
        if self.doc.lines.curve(curve).is_none() {
            self.reject(RejectReason::UnknownId, format!("no line {}", curve.0));
            return;
        }
        let before = self.doc.edges.bands().cuff(curve);
        if before.is_none() && mm.is_some() && self.elastic_ends(curve) {
            return;
        }
        let same = |open: &Open| open.gesture == gesture && open.curve == curve;
        if !self.cuffs.open.as_ref().is_some_and(same) {
            self.settle_cuff();
        }
        let open = self
            .cuffs
            .open
            .as_ref()
            .map(|open| (open.before, open.most));
        let fresh = open.is_none() && before.is_none() && mm.is_some();
        if fresh && self.cuff_problem(curve).is_some() {
            return;
        }
        let worn = self.cuffs.open.as_ref().map(|open| open.worn);
        let worn = worn.unwrap_or_else(|| self.worn());
        let (began, most) = open.unwrap_or_else(|| (before, self.cuff_room(curve, before)));
        let mm = match mm {
            Some(mm) if validate_cuff(mm).is_ok() => {
                let mm = stepped_cuff(mm);
                // As high as it is it stays, also at a size with less room.
                if before.map(f64::to_bits) == Some(mm.to_bits()) || most.is_none() {
                    return;
                }
                let held = began.filter(|own| own.to_bits() == mm.to_bits());
                held.or(most.map(|most| mm.min(most)))
            }
            // Refused by the document, or taken away.
            mm => mm,
        };
        let edit = Edit::SetCuff { curve, mm };
        match self.history.apply(&mut self.doc, edit, Some(gesture)) {
            Ok(dirty) => self.changed(dirty),
            Err(err) => {
                self.reject(err.into(), format!("{err}: {:?}", EditLabel::SetCuff));
                return;
            }
        }
        self.cuffs.open = Some(Open {
            curve,
            gesture,
            step: self.history.step(),
            before: began,
            most,
            worn,
        });
        self.cuff_chip_for = None;
    }

    /// Ends a drag of the height of a cuff before something else happens to the document, or to a copy
    /// of it that leaves: its line goes up now, in the step of the drag, which may go on.
    pub(super) fn settle_cuff(&mut self) {
        if let Some(gesture) = self.cuffs.open.as_ref().map(|open| open.gesture) {
            self.end_cuff(gesture);
        }
    }

    /// The highest cuff there is room for on the end of the sleeve along `curve`, with one `before`
    /// high on it now.
    fn cuff_room(&mut self, curve: CurveId, before: Option<f64>) -> Option<f64> {
        self.sync_body();
        self.read_end(curve);
        let doc = (&self.scene, &self.doc.lines, &self.doc.pieces);
        self.cuffs.find_home(curve, before, doc.0, doc.1);
        self.cuffs.room(doc)
    }

    /// The gesture `gesture` ends: the line of the cuff it set, if any, goes where the cuff puts it, in
    /// the same step. Nothing if the document has moved on since.
    pub(super) fn end_cuff(&mut self, gesture: GestureId) {
        let Some(open) = self.cuffs.open.take_if(|open| open.gesture == gesture) else {
            return;
        };
        let (curve, before, worn) = (open.curve, open.before, open.worn);
        let after = self.doc.edges.bands().cuff(curve);
        self.cuff_chip_for = None;
        if before.map(f64::to_bits) == after.map(f64::to_bits) || self.history.step() != open.step {
            return;
        }
        if self.history.open_gesture() != Some(gesture)
            && !self.history.reopen_step(open.step, gesture)
        {
            return;
        }
        self.sync_body();
        self.read_end(curve);
        let doc = (&self.scene, &self.doc.lines, &self.doc.pieces);
        if !self.cuffs.place(curve, (before, after), doc) {
            // Not where the drag began any more: the cuff stays as it was.
            self.edit_beside(Edit::SetCuff { curve, mm: before }, gesture);
            return;
        }
        // What comes off the lengthening, or goes back into it.
        let off = after.map_or(0.0, |mm| self.cuffs.off_drop(mm)) - self.cuffs.taken;
        for i in 0..self.cuffs.end.len() {
            let curve = self.cuffs.end[i];
            let mm = (self.doc.edges.drop(curve) - off).max(0.0);
            if off != 0.0 {
                self.edit_beside(Edit::SetCurveDrop { curve, mm }, gesture);
            }
        }
        for i in 0..self.cuffs.placed.len() {
            let (id, at) = self.cuffs.placed[i];
            if self.doc.lines.node(id) != Some(at) {
                self.edit_beside(Edit::MoveNode { id, at }, gesture);
            }
        }
        // A piece is where its seed is: under the end there is none.
        for (id, seed) in std::mem::take(&mut self.cuffs.seeds) {
            let name = self.doc.pieces.get(id).map(|p| p.name.to_owned());
            if let Some(name) = name.map(Box::new) {
                self.edit_beside(Edit::RemovePiece { id }, gesture);
                self.edit_beside(Edit::AddPiece { id, seed, name }, gesture);
            }
        }
        if before.is_none() && after.is_some() {
            self.cuff_step = Some(CuffStep {
                curve,
                gesture,
                step: self.history.step(),
                worn,
            });
        }
    }

    /// Takes back the cuff a tap put, once the garment is cut with it, if it does not hold or the wearer
    /// no more gets in: nothing of its step is left, and the chip says why. `true` if it did.
    pub(super) fn take_back_cuff(&mut self) -> bool {
        let Some(own) = self.cuff_step else {
            return false;
        };
        if self.history.step() != own.step {
            self.cuff_step = None;
            return false;
        }
        if self.history.open_gesture().is_some() || !self.scene.pattern.settled() {
            return false;
        }
        self.cuff_step = None;
        let pattern = &self.scene.pattern;
        let mut cuffs = pattern.bands().cuffs().iter();
        let cuff = cuffs.find(|c| c.band.curve == own.curve);
        let shut = own.worn && pattern.entry().is_some_and(|e| e.verdict == Verdict::No);
        // A cuff gets in the way of nothing but the hand.
        let why = cuff.and_then(|c| c.problem);
        let Some(why) = why.or(shut.then_some(CuffProblem::NoSeam)) else {
            return false;
        };
        if !self.history.reopen_step(own.step, own.gesture) {
            return false;
        }
        let dirty = self.history.cancel_gesture(&mut self.doc, own.gesture);
        self.changed(dirty);
        self.cuff_refused = Some(CuffRefused {
            curve: own.curve,
            step: self.history.step(),
            why,
        });
        (self.cuff_chip_for, self.cuffs.tried) = (None, None);
        true
    }

    /// Why the end of the sleeve along `curve`, which has no cuff, would not hold one, or what a tap has
    /// just found out.
    fn cuff_problem(&mut self, curve: CurveId) -> Option<CuffProblem> {
        let step = self.history.step();
        let refused = self
            .cuff_refused
            .filter(|r| (r.curve, r.step) == (curve, step));
        if let Some(refused) = refused {
            return Some(refused.why);
        }
        if !self.scene.pattern.settled() {
            return None;
        }
        let tried = self.try_put(Put::Cuff(curve), |edges| {
            edges.set_cuff(curve, Some(CUFF_DEFAULT_MM));
        });
        let shut = tried.shut_out.then_some(CuffProblem::NoSeam);
        let why = tried.cuff.or(shut)?;
        // The sleeve is cut higher with the cuff, and is wider there.
        let wide = self.scene.pattern.wide_above(curve, CUFF_DEFAULT_MM, why);
        (!wide).then_some(why)
    }

    /// Whether the end of the sleeve along `curve` has an elastic in its hem.
    fn elastic_ends(&mut self, curve: CurveId) -> bool {
        self.scene.pattern.sleeve_end(curve, &mut self.cuffs.end);
        let bands = self.doc.edges.bands();
        (self.cuffs.end.iter()).any(|&c| bands.elastic(c).is_some())
    }

    /// Reads the lines and the nodes of the end of the sleeve `curve` is of, and of its seams.
    fn read_end(&mut self, curve: CurveId) {
        let CuffLines {
            end,
            nodes,
            now,
            drop,
            ..
        } = &mut self.cuffs;
        self.scene.pattern.sleeve_end(curve, end);
        now.clear();
        let lines = &self.doc.lines;
        for line in end.iter().filter_map(|&curve| lines.curve(curve)) {
            add_nodes(now, lines, line);
        }
        let drops = end.iter().map(|&curve| self.doc.edges.drop(curve));
        *drop = drops.reduce(f64::min).unwrap_or(0.0);
        *nodes = now.len();
        for line in lines.curves() {
            let of_end = |id| now[..*nodes].iter().any(|&(own, _)| own == id);
            if line.nodes.iter().any(|&id| of_end(id)) {
                add_nodes(now, lines, line);
            }
        }
    }

    /// The chip of the cuff of the line selected, after the table is brought up to date.
    pub(super) fn refresh_cuff_chip(&mut self) {
        let key = self.chip_key(None);
        if self.cuff_chip_for != Some(key) {
            self.cuff_chip_for = Some(key);
            self.interaction.cuff = self.cuff_chip();
        }
        let Some(CuffChip { curve, .. }) = self.interaction.cuff else {
            return;
        };
        // The garment is asked once it is all there, and not in a gesture.
        let busy = self.history.open_gesture().is_some() || self.tool_gesture_open();
        if self.cuffs.tried.map(|(of, _)| of) != Some(key) && !busy && self.scene.pattern.settled()
        {
            let bare = self.doc.edges.bands().cuff(curve).is_none();
            let why = bare.then(|| self.cuff_problem(curve)).flatten();
            self.cuffs.tried = Some((key, why));
        }
        let tried = self.cuffs.tried.filter(|(of, _)| *of == key);
        if let Some(chip) = &mut self.interaction.cuff {
            chip.problem = tried.and_then(|(_, why)| why);
        }
    }

    fn cuff_chip(&mut self) -> Option<CuffChip> {
        if !matches!(self.interaction.mode, Mode::Lines | Mode::Pattern) {
            return None;
        }
        let selected = match self.interaction.selection? {
            SelectionView::Curve { id, .. } => id,
            SelectionView::Edge { curve, .. } => curve,
            SelectionView::Centre { .. }
            | SelectionView::Node { .. }
            | SelectionView::Piece { .. } => return None,
        };
        self.read_end(selected);
        let bands = self.doc.edges.bands();
        let mut cuffs = self.cuffs.end.iter();
        let cuff = cuffs.find_map(|&c| Some((c, bands.cuff(c)?)));
        let end = !self.cuffs.end.is_empty();
        let cuffs_elastic = (self.cuffs.end.iter()).any(|&c| bands.elastic(c).is_some());
        let (curve, mm) = match cuff {
            Some((curve, mm)) => (curve, Some(mm)),
            // One or the other: with an elastic in the hem no cuff is offered.
            None if end && !cuffs_elastic => (selected, None),
            None => return None,
        };
        // While the height is dragged the line is where the height before put it.
        let step = self.history.step();
        let open = self.cuffs.open.as_ref();
        let open = open.filter(|open| open.curve == curve && open.step == step);
        let most = match open.map(|open| open.most) {
            Some(most) => most,
            None => self.cuff_room(curve, mm),
        };
        // One that is there has its room, also at a size where a new one would have less.
        let most_mm = most.into_iter().chain(mm).reduce(f64::max);
        Some(CuffChip {
            curve,
            most_mm,
            problem: None,
        })
    }
}

/// Puts in `out` the seeds the end passes on its way up to a cuff `mm` high, each to a point of its
/// piece above the end: clear of the highest cuff, or of this one. `false` if one finds none.
fn clear_seeds(
    shift: &mut ArmShift,
    around: Around<'_>,
    way: (&Places, &Places),
    mm: f64,
    (scene, pieces): (&Scene, &Pieces),
    out: &mut Vec<(PieceId, Anchor)>,
) -> bool {
    #[allow(clippy::cast_possible_truncation)] // Heights, mm.
    let clear = [
        (CUFF_HEIGHT_MAX_MM - mm) as f32 + SEED_CLEAR_MM,
        SEED_CLEAR_MM,
    ];
    for piece in pieces.iter() {
        let region = scene.pieces.region(piece.id);
        let inside = |at: Anchor| {
            let point = around.body.surface_point(at);
            let cut = scene.pieces.last_cut();
            let at = cut.zip(point).and_then(|(cut, point)| cut.region_at(point));
            region.is_some() && at == region
        };
        let way = (way.0.as_slice(), way.1.as_slice());
        match shift.clear_seed(around, way, piece.seed, clear, inside) {
            Some(at) if at == piece.seed => {}
            Some(at) => out.push((piece.id, at)),
            None => return false,
        }
    }
    true
}

/// Puts in `out` the nodes of `line` that are not there yet.
fn add_nodes(out: &mut Places, lines: &Lines, line: CurveRef<'_>) {
    for &id in line.nodes {
        if let Some(at) = lines.node(id)
            && out.iter().all(|&(own, _)| own != id)
        {
            out.push((id, at));
        }
    }
}
