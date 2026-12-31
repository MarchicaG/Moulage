//! A line drawn across a piece leaves two pieces: the half without the seed becomes one, in the
//! step of the line, so that one undo takes both away.
//!
//! What was cut off is found on the cut ([`scene::halves`](crate::scene::halves)) once the gesture
//! is over: while the line is being drawn nothing is made. The new piece has the settings of the
//! first along the lines it borders too: its margins, how its centres are (a centre back that was a
//! seam stays one), its fullness, whether it is cut twice. What is set by line (a hem let down, a
//! zip, a waistband) goes where the line goes by itself.
//!
//! A line taken away, or moved until it no longer crosses, takes the pieces it made with it, in its
//! step too ([`Halves`]): they would be second pieces of one area, which the user never made. One with
//! a name is the user's, and stays; so do those of a file opened, which does not say who made them.
//!
//! A piece is where its seed is, and the seed of a piece just cut in two, left near the new line, would be
//! on the other side of it at another size: it goes to the middle of what the piece is now, in the same
//! step.
//!
//! What comes before the graph has got there (a save, the next step, both in the frame of the line)
//! finds the pieces made: [`Engine::settle_lines`]. The file holds what the user sees.
//!
//! Only a line edit of the user does it: a file opened and an undo are left as they are.
//!
//! An edit of the body makes no piece and takes none away, but a line may go over the seed of a small piece:
//! the seed goes back into the area the piece had, in the step of the size
//! ([`PieceScene::seeds_passed`](crate::scene::PieceScene)). In the document, so that the file opened again
//! has the same garment.

use super::Engine;
use crate::PieceStatus;
use crate::command::{Command, PointerPhase};
use crate::edit::{Dirty, Edit, EditLabel, GestureId};
use crate::lines::Anchor;
use crate::pieces::{Copies, EdgeKey, PieceId, PieceRef};
use crate::scene::anchor;
use crate::scene::halves::CutOff;

/// The gesture of the edits of this module: the step of the line is opened again and closed at once.
const HALVES_GESTURE: GestureId = GestureId(u32::MAX - 1);

/// Whether `edit` moves where the lines cut.
pub(super) fn moves_lines(edit: &Edit) -> bool {
    matches!(
        edit,
        Edit::AddNode { .. }
            | Edit::MoveNode { .. }
            | Edit::AddCurve { .. }
            | Edit::SetCurveNodes { .. }
            | Edit::SetCurveKind { .. }
            | Edit::RemoveCurve { .. }
            | Edit::RemoveNode { .. }
    )
}

/// Whether `cmd` writes the document, or makes, takes back or picks a step on top of the line's: the
/// pieces of the line are made before it.
pub(super) fn after_the_line(cmd: &Command) -> bool {
    let down = PointerPhase::Down;
    match cmd {
        Command::Pointer { phase, .. } | Command::PatternPointer { phase, .. } => *phase == down,
        Command::SaveDocument {}
        | Command::TraceReference { .. }
        | Command::DeleteSelection { .. } => true,
        Command::SetMode { .. } => false,
        cmd => super::moves_history(cmd),
    }
}

/// The pieces of this module, each with the document it was made in ([`History::loaded`]): another
/// document may give the same id to a piece of the user.
///
/// [`History::loaded`]: crate::history::History::loaded
#[derive(Debug, Default)]
pub(super) struct Halves(Vec<(u32, PieceId)>);

impl Engine {
    /// After an edit that changed `dirty`; `line`, it moves the lines ([`moves_lines`]).
    pub(super) fn note_lines(&mut self, line: bool, dirty: Dirty) {
        if line && !dirty.is_empty() {
            self.line_step = Some(self.history.step());
            self.body_step = None;
            self.scene.pieces.watch_halves(false);
        } else if dirty.contains(Dirty::AVATAR) && self.doc.pieces.len() > 1 {
            self.body_step = Some(self.history.step());
            self.scene.pieces.watch_halves(true);
        }
    }

    /// Brings the lines and the cut up to date, with no cap, and makes the pieces of the last line
    /// edit, for a command that cannot wait for the graph ([`after_the_line`]). Nothing while its
    /// gesture is open.
    #[cold]
    #[inline(never)]
    pub(super) fn settle_lines(&mut self) {
        if self.history.open_gesture().is_some() || self.tool_gesture_open() {
            return;
        }
        let _span = tracing::info_span!("settle_lines").entered();
        self.sync_body_with(false);
        self.update_curves(f64::INFINITY, None);
        self.cut_waits = false;
        self.update_pieces();
        self.keep_halves();
    }

    /// Makes pieces of what the last line edit cut off the others, and takes away those it left
    /// without an area of their own, when its gesture is over and the body is cut along it. `true`
    /// if the document changed.
    pub(super) fn keep_halves(&mut self) -> bool {
        let busy = self.history.open_gesture().is_some() || self.tool_gesture_open();
        if busy || self.curves_pending > 0 || self.cut_waits {
            return false;
        }
        if self.line_step.is_none() {
            return self.keep_seeds();
        }
        let step = self.line_step.take();
        let last = step == Some(self.history.step()) && !self.history.can_redo();
        let topo = self.scene.body.topology();
        let cut_off = if last {
            self.scene.pieces.cut_off(topo)
        } else {
            Vec::new()
        };
        self.scene.pieces.settle_halves();
        let there = |of: &CutOff| self.doc.pieces.get(of.of).is_some();
        let cut_off: Vec<CutOff> = cut_off.into_iter().filter(there).collect();
        let twins = if last { self.twins() } else { Vec::new() };
        let moved = self.seeds_near(&cut_off);
        let Some(step) = step.filter(|_| !cut_off.is_empty() || !twins.is_empty()) else {
            return false;
        };
        if !self.history.reopen_step(step, HALVES_GESTURE) {
            return false;
        }
        for id in twins {
            self.remove_half(id);
        }
        for (id, seed) in moved {
            self.move_seed(id, seed);
        }
        for half in &cut_off {
            self.add_half(half);
        }
        self.end_gesture(HALVES_GESTURE);
        true
    }

    /// Puts the seeds a line went over in the last edit of the body back into the areas of their pieces.
    fn keep_seeds(&mut self) -> bool {
        let Some(step) = self.body_step.take() else {
            return false;
        };
        let last = step == self.history.step() && !self.history.can_redo();
        let passed = if last {
            self.scene.pieces.seeds_passed(self.scene.body.topology())
        } else {
            Vec::new()
        };
        self.scene.pieces.settle_halves();
        if passed.is_empty() || !self.history.reopen_step(step, HALVES_GESTURE) {
            return false;
        }
        for (id, seed) in passed {
            self.move_seed(id, anchor(seed));
        }
        self.end_gesture(HALVES_GESTURE);
        true
    }

    /// The seeds of the pieces `cut_off` was cut off that are too near to a line, and where they go. Of
    /// no other: a piece whose line was taken away has the whole body for a region until the next one is
    /// drawn, and its seed must be where it was.
    fn seeds_near(&self, cut_off: &[CutOff]) -> Vec<(PieceId, Anchor)> {
        let (body, pieces) = (&self.scene.body, &self.scene.pieces);
        let surface = (body.topology(), body.positions());
        let clear = |piece: PieceRef<'_>| {
            let (region, seed) = (pieces.region(piece.id)?, body.surface_point(piece.seed)?);
            let to = pieces.clear_seed(surface, region, seed)?;
            Some((piece.id, anchor(to)))
        };
        let cut = |piece: &PieceRef<'_>| cut_off.iter().any(|half| half.of == piece.id);
        let pieces = self.doc.pieces.iter().filter(cut);
        pieces.filter_map(clear).collect()
    }

    /// Puts the seed of piece `id`, which stays what it is, at `seed`.
    fn move_seed(&mut self, id: PieceId, seed: Anchor) {
        let Some(name) = self.doc.pieces.get(id).map(|p| p.name.to_owned()) else {
            return;
        };
        let name = Box::new(name);
        for edit in [Edit::RemovePiece { id }, Edit::AddPiece { id, seed, name }] {
            let gesture = Some(HALVES_GESTURE);
            if let Err(reason) = self.apply_line_edit(edit, gesture, EditLabel::AddPiece) {
                self.reject(reason, format!("seed of piece {}", id.0));
                return;
            }
        }
    }

    fn add_half(&mut self, half: &CutOff) {
        let Some(id) = self.new_piece_id() else {
            return;
        };
        let mut edits = vec![Edit::AddPiece {
            id,
            seed: anchor(half.seed),
            name: Box::default(),
        }];
        self.settings_of(half, id, &mut edits);
        for edit in edits {
            let gesture = Some(HALVES_GESTURE);
            if let Err(reason) = self.apply_line_edit(edit, gesture, EditLabel::AddPiece) {
                self.reject(reason, format!("half of piece {}", half.of.0));
                return;
            }
        }
        self.halves.0.push((self.history.loaded(), id));
    }

    /// The pieces made here, without a name, whose area is that of another piece now.
    fn twins(&self) -> Vec<PieceId> {
        let loaded = self.history.loaded();
        let made = |id: PieceId| {
            let unnamed = self.doc.pieces.get(id).is_some_and(|p| p.name.is_empty());
            unnamed && self.halves.0.contains(&(loaded, id))
        };
        let mut out: Vec<PieceId> = Vec::new();
        for &id in self.doc.pieces.ids() {
            if let PieceStatus::Twin { of } = self.scene.pieces.status(id).0
                && let Some(id) = [id, of].into_iter().find(|&id| made(id))
                && !out.contains(&id)
            {
                out.push(id);
            }
        }
        out
    }

    /// Takes piece `id` away with its settings: nothing of it was asked for.
    fn remove_half(&mut self, id: PieceId) {
        let edges = &self.doc.edges;
        let own = |edge: &EdgeKey| edge.piece == id;
        let mut edits = Vec::new();
        if self.doc.mirrored.copies(id) != Copies::One {
            let copies = Copies::One;
            edits.push(Edit::SetPieceCopies { id, copies });
        }
        let allowances = edges.allowances().map(|(edge, _)| edge).filter(own);
        edits.extend(allowances.map(|edge| Edit::SetEdgeAllowance { edge, mm: None }));
        let centres = edges.centres().map(|(edge, _)| edge).filter(own);
        edits.extend(centres.map(|edge| Edit::SetEdgeCentre { edge, kind: None }));
        let spreads = edges.spreads().map(|(edge, _)| edge).filter(own);
        edits.extend(spreads.map(|edge| Edit::SetEdgeSpread { edge, ratio: None }));
        let gathered = edges.gathered_edges().iter().copied().filter(own);
        edits.extend(gathered.map(|edge| Edit::SetEdgeGathered { edge, on: false }));
        edits.push(Edit::RemovePiece { id });
        for edit in edits {
            let gesture = Some(HALVES_GESTURE);
            if let Err(reason) = self.apply_line_edit(edit, gesture, EditLabel::RemovePiece) {
                self.reject(reason, format!("half {}", id.0));
                return;
            }
        }
    }

    /// The edits that give piece `id`, the region of `half`, the settings of the piece it was of.
    fn settings_of(&self, half: &CutOff, id: PieceId, out: &mut Vec<Edit>) {
        let edges = &self.doc.edges;
        let own = |edge: EdgeKey| {
            let borders = || self.scene.pieces.region_borders(half.region, edge.curve);
            (edge.piece == half.of && borders()).then_some(EdgeKey { piece: id, ..edge })
        };
        if self.doc.mirrored.copies(half.of) == Copies::MirroredPair {
            let copies = Copies::MirroredPair;
            out.push(Edit::SetPieceCopies { id, copies });
        }
        out.extend(edges.allowances().filter_map(|(edge, mm)| {
            let (edge, mm) = (own(edge)?, Some(mm));
            Some(Edit::SetEdgeAllowance { edge, mm })
        }));
        out.extend(edges.centres().filter_map(|(edge, kind)| {
            let (edge, kind) = (own(edge)?, Some(kind));
            Some(Edit::SetEdgeCentre { edge, kind })
        }));
        out.extend(edges.spreads().filter_map(|(edge, ratio)| {
            let edge = own(edge)?;
            let ratio = Some(ratio);
            Some(Edit::SetEdgeSpread { edge, ratio })
        }));
        out.extend(edges.gathered_edges().iter().filter_map(|&edge| {
            let edge = own(edge)?;
            Some(Edit::SetEdgeGathered { edge, on: true })
        }));
    }
}
