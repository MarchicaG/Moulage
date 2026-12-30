//! Undo history: a log of forward/inverse edit pairs grouped in blocks, plus in-memory
//! checkpoints.
//!
//! Entries `[0, undo_len)` are applied to the document, entries `[undo_len, len)` can be
//! redone. Invariant: the document equals the initial document with the forward edits of
//! the first `undo_len` entries applied in order.
//!
//! Blocks (D22): every entry belongs to a block, a contiguous run of entries that undo and
//! redo treat as one step. An edit without a gesture is a block of one entry. The first
//! effective edit of a gesture opens a block; the block stays *open* until
//! [`History::close_gesture`], undo, redo, cancel, an edit without a gesture or an edit of
//! another gesture. Every effective edit of the open gesture lands in the open block, so
//! a gesture that touches several keys is still one step. A gesture id used again after
//! its block closed opens a new block. `undo_len` always sits on a block boundary.
//!
//! Merging (D10): inside the open block, an edit with the same merge key as the top entry
//! replaces its forward edit instead of pushing a new entry (first inverse, last forward).
//! An edit of a setting of an edge or a line (allowance, drop, opening: state of its own key
//! alone, checked against nothing the open block can change) merges with the entry of the
//! open block that has its key even when that entry is not the top, as long as only such
//! settings lie above it: a gesture that writes several pieces at every frame (the opening
//! of a hem, M3-T24) keeps one entry per key, not one per frame. The entries of different
//! keys touch disjoint state, so they commute.
//! Only an open block merges or can be cancelled. Edits that are rejected or have no effect
//! change nothing, not even the redo stack or the open block.
//!
//! Checkpoints are clones of the document, never saved, indexed by entry: a block may span
//! one. One is taken just before pushing an entry at an index multiple of
//! [`CHECKPOINT_INTERVAL`]; the initial document and the last `MAX_CHECKPOINTS - 1` are
//! kept. [`History::rebuild`] reconstructs any state by replaying forward edits from the
//! nearest checkpoint at or below it: up to about [`CHECKPOINT_INTERVAL`] edits above the
//! oldest recent checkpoint, but up to every entry below it, where only the initial document
//! is left. This is how the history checks itself and repairs the document when an edit
//! fails while undoing, redoing or cancelling a block: the document is rebuilt at the
//! block boundary the step was heading to.

use crate::doc::Document;
use crate::edit::{Dirty, Edit, EditError, EditLabel, GestureId, MergeKey};

/// A checkpoint is taken every this many entries.
pub const CHECKPOINT_INTERVAL: u32 = 50;
/// Checkpoints kept in memory: the initial one plus the most recent `MAX_CHECKPOINTS - 1`.
pub const MAX_CHECKPOINTS: usize = 8;

const INTERVAL: usize = CHECKPOINT_INTERVAL as usize;
const MAX_RECENT: usize = MAX_CHECKPOINTS - 1;

struct Entry {
    forward: Edit,
    inverse: Edit,
    /// Ordinal of the block among the blocks of the history: the first block is 0 and
    /// consecutive blocks differ by one, so `block + 1` is the number of steps up to and
    /// including this entry. Non-decreasing along `entries`.
    block: usize,
    /// Label of the block, the same on all its entries.
    label: EditLabel,
    /// Identity of the block ([`History::step`]): given when the block is made, never given
    /// again, the same on all its entries.
    step: u32,
    /// [`History::loaded`] with this entry applied.
    loaded: u32,
}

/// State of the document after the first `at` entries.
struct Checkpoint {
    at: usize,
    doc: Document,
}

/// The open block: entries `[start, undo_len)`, possibly none after a drag back to the
/// start.
#[derive(Clone, Copy)]
struct OpenBlock {
    gesture: GestureId,
    start: usize,
    label: EditLabel,
}

/// Undo and redo for a [`Document`] owned by the caller.
pub struct History {
    entries: Vec<Entry>,
    /// Number of applied entries (`undo_len`).
    cursor: usize,
    open: Option<OpenBlock>,
    /// Checkpoint at 0.
    initial: Document,
    /// Sorted by `at`, all `0 < at <= entries.len()`, at most `MAX_RECENT`.
    recent: Vec<Checkpoint>,
    repaired: bool,
    /// The identity the next block gets; 0 is the document the history starts from.
    next_step: u32,
}

impl History {
    /// Empty history for a document currently equal to `initial`.
    pub fn new(initial: &Document) -> Self {
        Self {
            entries: Vec::new(),
            cursor: 0,
            open: None,
            initial: initial.clone(),
            recent: Vec::with_capacity(MAX_RECENT + 1),
            repaired: false,
            next_step: 1,
        }
    }

    /// [`History::apply_labeled`] with the label of the edit itself.
    ///
    /// # Errors
    /// [`EditError`] if the edit is invalid; nothing changes.
    pub fn apply(
        &mut self,
        doc: &mut Document,
        edit: Edit,
        gesture: Option<GestureId>,
    ) -> Result<Dirty, EditError> {
        self.apply_labeled(doc, edit, gesture, None)
    }

    /// Applies `edit` to `doc` and records it in the block of `gesture`.
    ///
    /// `label` names the user action for the undo and redo buttons (default: the edit's own
    /// label). It counts only on the edit that opens a block: the block keeps that label.
    ///
    /// Returns [`Dirty::NONE`] if the edit has no effect. An effective edit that does not
    /// merge clears the redo stack.
    ///
    /// # Errors
    /// [`EditError`] if the edit is invalid; nothing changes.
    pub fn apply_labeled(
        &mut self,
        doc: &mut Document,
        edit: Edit,
        gesture: Option<GestureId>,
        label: Option<EditLabel>,
    ) -> Result<Dirty, EditError> {
        if let Some(at) = self.merge_at(&edit, gesture) {
            let Some(applied) = doc.apply(&edit)? else {
                return Ok(Dirty::NONE);
            };
            // The entry changes, so the state after it does too.
            self.drop_checkpoints_after(at);
            let entry = &mut self.entries[at];
            entry.forward = edit;
            // A drag back to where it started leaves nothing to undo. Edits are absolute,
            // so equal forward and inverse means the entry has no effect. The block stays
            // open, even if it is now empty.
            if entry.forward == entry.inverse {
                self.entries.remove(at);
                self.cursor -= 1;
            }
            return Ok(applied.dirty);
        }

        let needs_checkpoint = self.cursor.is_multiple_of(INTERVAL)
            && self.cursor > 0
            && !self.recent.iter().any(|c| c.at == self.cursor);
        let snapshot = needs_checkpoint.then(|| doc.clone());
        let Some(applied) = doc.apply(&edit)? else {
            return Ok(Dirty::NONE);
        };

        self.entries.truncate(self.cursor);
        self.drop_checkpoints_after(self.cursor);
        if let Some(doc) = snapshot {
            self.recent.push(Checkpoint {
                at: self.cursor,
                doc,
            });
            if self.recent.len() > MAX_RECENT {
                self.recent.remove(0);
            }
        }
        let joined = self.open.filter(|o| Some(o.gesture) == gesture);
        let label = joined.map_or_else(|| label.unwrap_or_else(|| edit.label()), |o| o.label);
        self.open = match (gesture, joined) {
            (_, Some(open)) => Some(open),
            (Some(gesture), None) => Some(OpenBlock {
                gesture,
                start: self.cursor,
                label,
            }),
            (None, None) => None,
        };
        let top_block = self.cursor.checked_sub(1).map(|t| self.entries[t].block);
        let block = match (joined, top_block) {
            // The open block still has entries: the new one goes on top of them.
            (Some(open), Some(top)) if self.cursor > open.start => top,
            (_, Some(top)) => top + 1,
            (_, None) => 0,
        };
        // A block that already has entries keeps its identity; a new one gets the next.
        let step = match self.cursor.checked_sub(1).map(|t| &self.entries[t]) {
            Some(top) if top.block == block => top.step,
            _ => {
                let step = self.next_step;
                self.next_step = self.next_step.wrapping_add(1).max(1);
                step
            }
        };
        let loaded = if matches!(label, EditLabel::LoadDocument | EditLabel::DrawGarment) {
            step
        } else {
            self.loaded()
        };
        self.entries.push(Entry {
            forward: edit,
            inverse: applied.inverse,
            block,
            label,
            step,
            loaded,
        });
        self.cursor += 1;
        Ok(applied.dirty)
    }

    /// Closes the open block, if any: later edits of the same gesture open a new block and
    /// the gesture can no longer be cancelled.
    pub fn close_gesture(&mut self) {
        self.open = None;
    }

    /// Opens the top block again for the edits of `gesture`, if it is the one of `step`
    /// ([`History::step`]) and there is nothing to redo: what follows from a command once the
    /// table is computed is in the step of that command. The caller closes it. `false`, and
    /// nothing changes, otherwise, and while a gesture is open.
    pub fn reopen_step(&mut self, step: u32, gesture: GestureId) -> bool {
        let top = self.entries.last().filter(|e| e.step == step);
        let Some(top) = top.filter(|_| self.cursor == self.entries.len()) else {
            return false;
        };
        if self.open.is_some() {
            return false;
        }
        let (block, label) = (top.block, top.label);
        self.open = Some(OpenBlock {
            gesture,
            start: self.entries.partition_point(|e| e.block < block),
            label,
        });
        true
    }

    /// Gesture of the open block, if any.
    pub fn open_gesture(&self) -> Option<GestureId> {
        self.open.map(|o| o.gesture)
    }

    /// Reverts the open block if it belongs to `gesture`, leaving nothing to redo.
    /// Does nothing for a gesture already closed.
    pub fn cancel_gesture(&mut self, doc: &mut Document, gesture: GestureId) -> Dirty {
        let Some(open) = self.open.filter(|o| o.gesture == gesture) else {
            return Dirty::NONE;
        };
        debug_assert_eq!(self.cursor, self.entries.len());
        self.open = None;
        let dirty = self.revert(doc, open.start);
        self.entries.truncate(open.start);
        self.drop_checkpoints_after(open.start);
        dirty
    }

    /// Reverts every block from the one of `step` ([`History::step`]) up, closed or open,
    /// leaving nothing to redo: the history as it was before that block was made ("Scarta"
    /// on the garment of a sketch after edits of the user, review M6-a-1 M4). `None`, and
    /// nothing changes, if no applied block has that identity.
    pub fn discard_step(&mut self, doc: &mut Document, step: u32) -> Option<Dirty> {
        if step == 0 {
            return None;
        }
        let start = self.entries[..self.cursor]
            .iter()
            .position(|e| e.step == step)?;
        self.open = None;
        let dirty = self.revert(doc, start);
        self.entries.truncate(start);
        self.drop_checkpoints_after(start);
        Some(dirty)
    }

    /// Undoes the top block. `None` if there is nothing to undo.
    pub fn undo(&mut self, doc: &mut Document) -> Option<Dirty> {
        let top = self.cursor.checked_sub(1)?;
        let block = self.entries[top].block;
        let start = self.entries[..top].partition_point(|e| e.block < block);
        self.open = None;
        Some(self.revert(doc, start))
    }

    /// Redoes the next block. `None` if there is nothing to redo.
    pub fn redo(&mut self, doc: &mut Document) -> Option<Dirty> {
        let block = self.entries.get(self.cursor)?.block;
        let end = self.cursor + self.entries[self.cursor..].partition_point(|e| e.block == block);
        self.open = None;
        let mut dirty = Dirty::NONE;
        let mut failed = false;
        for entry in &self.entries[self.cursor..end] {
            if let Ok(Some(applied)) = doc.apply(&entry.forward) {
                dirty |= applied.dirty;
            } else {
                failed = true;
                break;
            }
        }
        if failed {
            dirty = self.repair(doc, end);
        }
        self.cursor = end;
        Some(dirty)
    }

    pub fn can_undo(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_redo(&self) -> bool {
        self.cursor < self.entries.len()
    }

    /// Label of the block that [`History::undo`] would revert.
    pub fn undo_label(&self) -> Option<EditLabel> {
        let top = self.cursor.checked_sub(1)?;
        Some(self.entries[top].label)
    }

    /// Label of the block that [`History::redo`] would restore.
    pub fn redo_label(&self) -> Option<EditLabel> {
        self.entries.get(self.cursor).map(|e| e.label)
    }

    /// Identity of the state of the document as undo and redo see it: that of the top block
    /// applied, 0 at the start of the history. Every block gets its own when it is made (an
    /// edit after an undo makes a new one, never one already given); undo and redo bring
    /// back the identity of the block they land on. The edits merged into an open block (a
    /// drag) keep it. Not saved: it lives as long as the history.
    pub fn step(&self) -> u32 {
        self.cursor
            .checked_sub(1)
            .map_or(0, |top| self.entries[top].step)
    }

    /// [`History::step`] of the last `loadDocument` or `drawGarment` at or below the top
    /// block applied (a file opened, an example, "Nuovo", the garment of a sketch); 0 if
    /// none: which document the one shown comes from. Edits on it keep it; undoing the load brings back the one before.
    pub fn loaded(&self) -> u32 {
        self.cursor
            .checked_sub(1)
            .map_or(0, |top| self.entries[top].loaded)
    }

    /// Number of steps (blocks) that can be undone.
    pub fn undo_steps(&self) -> usize {
        self.cursor
            .checked_sub(1)
            .map_or(0, |top| self.entries[top].block + 1)
    }

    /// Number of steps (blocks) that can be redone.
    pub fn redo_steps(&self) -> usize {
        self.entries.last().map_or(0, |e| e.block + 1) - self.undo_steps()
    }

    /// Number of entries that can be undone; the argument of [`History::rebuild`].
    pub fn undo_len(&self) -> usize {
        self.cursor
    }

    /// Number of entries that can be redone.
    pub fn redo_len(&self) -> usize {
        self.entries.len() - self.cursor
    }

    /// State of the document with the first `undo_len` entries applied, replayed from the
    /// nearest checkpoint. `undo_len` is clamped to the number of entries and may fall
    /// inside a block.
    pub fn rebuild(&self, undo_len: usize) -> Document {
        let len = undo_len.min(self.entries.len());
        let kept = self.recent.partition_point(|c| c.at <= len);
        let (from, mut doc) = match kept.checked_sub(1) {
            Some(i) => (self.recent[i].at, self.recent[i].doc.clone()),
            None => (0, self.initial.clone()),
        };
        for entry in &self.entries[from..len] {
            if let Err(err) = doc.apply(&entry.forward) {
                tracing::error!(%err, "history entry cannot be replayed");
            }
        }
        doc
    }

    /// `true` if `doc` equals the state rebuilt from the checkpoints.
    pub fn verify(&self, doc: &Document) -> bool {
        self.rebuild(self.cursor) == *doc
    }

    /// `true` once after the history had to rebuild the document because an edit failed.
    pub fn take_repaired(&mut self) -> bool {
        std::mem::take(&mut self.repaired)
    }

    /// The entry of the open block `edit` merges into, if any: the top one with its key,
    /// or, for a setting ([`is_setting`]), the one with its key below settings
    /// only. See the [module docs](self).
    fn merge_at(&self, edit: &Edit, gesture: Option<GestureId>) -> Option<usize> {
        let (Some(gesture), Some(open)) = (gesture, self.open) else {
            return None;
        };
        if open.gesture != gesture || self.cursor <= open.start {
            return None;
        }
        let key = edit.merge_key()?;
        let block = &self.entries[open.start..self.cursor];
        let top = self.cursor - 1;
        if block.last()?.forward.merge_key() == Some(key) {
            return Some(top);
        }
        if !is_setting(key) {
            return None;
        }
        block
            .iter()
            .rev()
            .map(|e| e.forward.merge_key())
            .take_while(|k| k.is_some_and(is_setting))
            .position(|k| k == Some(key))
            .map(|k| top - k)
    }

    /// Applies the inverses of entries `[start, undo_len)` from the top down and moves the
    /// cursor to `start`. If one fails, rebuilds the document at `start` instead.
    fn revert(&mut self, doc: &mut Document, start: usize) -> Dirty {
        let mut dirty = Dirty::NONE;
        let mut failed = false;
        for entry in self.entries[start..self.cursor].iter().rev() {
            if let Ok(Some(applied)) = doc.apply(&entry.inverse) {
                dirty |= applied.dirty;
            } else {
                failed = true;
                break;
            }
        }
        if failed {
            dirty = self.repair(doc, start);
        }
        self.cursor = start;
        dirty
    }

    /// Removes the checkpoints that depend on entries from index `index` on.
    fn drop_checkpoints_after(&mut self, index: usize) {
        let kept = self.recent.partition_point(|c| c.at <= index);
        self.recent.truncate(kept);
    }

    fn repair(&mut self, doc: &mut Document, undo_len: usize) -> Dirty {
        tracing::warn!(undo_len, "history edit failed, rebuilding document");
        *doc = self.rebuild(undo_len);
        self.repaired = true;
        Dirty::ALL
    }
}

/// Whether `key` is a setting of an edge or of a line: state of its own key alone, which no
/// edit of another key changes or validates against within a gesture. Such entries commute,
/// so an edit may merge into one that is not the top (M3-T24).
const fn is_setting(key: MergeKey) -> bool {
    matches!(
        key,
        MergeKey::Allowance(_)
            | MergeKey::Drop(_)
            | MergeKey::Spread(_)
            | MergeKey::Fan(_)
            | MergeKey::Closure(_)
            | MergeKey::Slit(_)
            | MergeKey::Pocket(_)
            | MergeKey::Band(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Measurement;

    const KEYS: [Measurement; 3] = [Measurement::Waist, Measurement::Hips, Measurement::Bust];

    fn set(key: Measurement, value_mm: f64) -> Edit {
        Edit::SetMeasurement { key, value_mm }
    }

    /// Distinct in-range value for step `i`, never equal to the initial one.
    fn value(key: Measurement, i: usize) -> f64 {
        let spec = key.spec();
        #[expect(clippy::cast_precision_loss, reason = "small test indices")]
        let v = spec.min_mm + 1.0 + 0.5 * (i % 200) as f64;
        assert!(spec.contains(v) && v < spec.initial_mm);
        v
    }

    struct Fixture {
        doc: Document,
        history: History,
        /// `states[k]` = document after the first `k` entries.
        states: Vec<Document>,
    }

    impl Fixture {
        fn new() -> Self {
            let doc = Document::default();
            Self {
                history: History::new(&doc),
                states: vec![doc.clone()],
                doc,
            }
        }

        /// Pushes one new entry without a gesture.
        fn push(&mut self, i: usize) {
            let key = KEYS[i % KEYS.len()];
            let d = self.apply(set(key, value(key, i)), None);
            assert_eq!(d, Dirty::AVATAR);
        }

        fn apply(&mut self, edit: Edit, gesture: Option<GestureId>) -> Dirty {
            let d = self.history.apply(&mut self.doc, edit, gesture).unwrap();
            self.states.truncate(self.history.undo_len());
            self.states.push(self.doc.clone());
            self.states.truncate(self.history.undo_len() + 1);
            d
        }

        fn checkpoints(&self) -> Vec<usize> {
            std::iter::once(0)
                .chain(self.history.recent.iter().map(|c| c.at))
                .collect()
        }

        fn assert_consistent(&self) {
            assert_eq!(self.states.len(), self.history.entries.len() + 1);
            assert_eq!(self.states[self.history.undo_len()], self.doc);
            assert!(self.history.verify(&self.doc));
            for (k, state) in self.states.iter().enumerate() {
                assert_eq!(&self.history.rebuild(k), state, "rebuild({k})");
            }
            for c in &self.history.recent {
                assert_eq!(c.doc, self.states[c.at], "checkpoint {}", c.at);
            }
            // Blocks are numbered 0, 1, 2… along the entries, each a contiguous run.
            let entries = &self.history.entries;
            if let Some(first) = entries.first() {
                assert_eq!(first.block, 0);
            }
            for (i, pair) in entries.windows(2).enumerate() {
                let (a, b) = (&pair[0], &pair[1]);
                assert!(
                    b.block == a.block || b.block == a.block + 1,
                    "block gap after entry {i}"
                );
                if b.block == a.block {
                    assert_eq!(b.label, a.label, "label inside block {}", a.block);
                }
            }
            let blocks = entries.last().map_or(0, |e| e.block + 1);
            assert_eq!(
                self.history.undo_steps() + self.history.redo_steps(),
                blocks
            );
            // The cursor sits on a block boundary.
            let c = self.history.undo_len();
            if c > 0 && c < self.history.entries.len() {
                assert_ne!(
                    self.history.entries[c - 1].block,
                    self.history.entries[c].block
                );
            }
        }

        fn undo(&mut self) -> Dirty {
            self.history.undo(&mut self.doc).unwrap()
        }

        fn redo(&mut self) -> Dirty {
            self.history.redo(&mut self.doc).unwrap()
        }
    }

    #[test]
    fn gesture_merges_into_one_entry() {
        let mut f = Fixture::new();
        let g = Some(GestureId(1));
        for v in [730.0, 740.0, 750.0] {
            assert_eq!(f.apply(set(Measurement::Waist, v), g), Dirty::AVATAR);
        }
        assert_eq!(f.history.undo_len(), 1);
        assert_eq!(
            f.history.undo_label(),
            Some(EditLabel::SetMeasurement {
                key: Measurement::Waist
            })
        );
        f.assert_consistent();
        f.history.undo(&mut f.doc).unwrap();
        assert_eq!(f.doc, Document::default());
        f.history.redo(&mut f.doc).unwrap();
        assert_eq!(f.doc.avatar.measurements.get(Measurement::Waist), 750.0);
        f.assert_consistent();
    }

    #[test]
    fn different_key_in_same_gesture_does_not_merge() {
        let mut f = Fixture::new();
        let g = Some(GestureId(1));
        f.apply(set(Measurement::Waist, 730.0), g);
        f.apply(set(Measurement::Hips, 1010.0), g);
        f.apply(set(Measurement::Hips, 1020.0), g);
        assert_eq!(f.history.undo_len(), 2);
        assert_eq!(f.history.undo_steps(), 1);
        f.assert_consistent();
    }

    #[test]
    fn no_merge_after_undo_redo_or_other_gesture() {
        let mut f = Fixture::new();
        let g = Some(GestureId(1));
        f.apply(set(Measurement::Waist, 730.0), g);
        f.history.undo(&mut f.doc).unwrap();
        f.history.redo(&mut f.doc).unwrap();
        f.apply(set(Measurement::Waist, 740.0), g);
        assert_eq!(f.history.undo_len(), 2);
        f.apply(set(Measurement::Waist, 750.0), Some(GestureId(2)));
        f.apply(set(Measurement::Waist, 760.0), g);
        assert_eq!(f.history.undo_len(), 4);
        f.apply(set(Measurement::Waist, 770.0), None);
        f.apply(set(Measurement::Waist, 780.0), None);
        assert_eq!(f.history.undo_len(), 6);
        // Every entry is a block of its own.
        assert_eq!(f.history.undo_steps(), 6);
        f.assert_consistent();
    }

    #[test]
    fn drag_back_to_start_leaves_no_entry() {
        let mut f = Fixture::new();
        f.push(0);
        let g = Some(GestureId(3));
        let start = f.doc.avatar.measurements.get(Measurement::Rise);
        f.apply(set(Measurement::Rise, 300.0), g);
        f.apply(set(Measurement::Rise, start), g);
        assert_eq!(f.history.undo_len(), 1);
        assert!(!f.history.can_redo());
        // The gesture is still open: moving again creates a fresh entry.
        f.apply(set(Measurement::Rise, 310.0), g);
        assert_eq!(f.history.undo_len(), 2);
        f.assert_consistent();
    }

    #[test]
    fn merge_across_checkpoint_boundary() {
        // Gesture whose entry sits just below the boundary: index 49.
        let mut f = Fixture::new();
        for i in 0..49 {
            f.push(i);
        }
        let g = Some(GestureId(9));
        for v in [701.0, 702.0, 703.0] {
            f.apply(set(Measurement::Underbust, v), g);
        }
        assert_eq!(f.history.undo_len(), 50);
        assert_eq!(f.checkpoints(), [0]);
        // The next entry takes the checkpoint at 50, which includes the merged edit.
        f.apply(set(Measurement::Underbust, 704.0), Some(GestureId(10)));
        assert_eq!(f.checkpoints(), [0, 50]);
        assert_eq!(
            f.history.recent[0]
                .doc
                .avatar
                .measurements
                .get(Measurement::Underbust),
            703.0
        );
        f.assert_consistent();

        // Gesture whose entry sits exactly at the boundary: the checkpoint is taken before
        // its first edit and stays valid while it merges.
        let mut f = Fixture::new();
        for i in 0..50 {
            f.push(i);
        }
        for v in [701.0, 702.0, 703.0] {
            f.apply(set(Measurement::Underbust, v), g);
        }
        assert_eq!(f.history.undo_len(), 51);
        assert_eq!(f.checkpoints(), [0, 50]);
        f.assert_consistent();
    }

    #[test]
    fn checkpoint_invalidated_when_entry_below_merges() {
        // A multi-key gesture straddles the boundary; its upper entry vanishes (drag back),
        // then the lower one merges again: the checkpoint after it must not survive.
        let mut f = Fixture::new();
        for i in 0..49 {
            f.push(i);
        }
        let g = Some(GestureId(4));
        f.apply(set(Measurement::Height, 1700.0), g); // entry 49
        let shoulders = f.doc.avatar.measurements.get(Measurement::Shoulders);
        f.apply(set(Measurement::Shoulders, 420.0), g); // entry 50, checkpoint at 50
        assert_eq!(f.checkpoints(), [0, 50]);
        f.apply(set(Measurement::Shoulders, shoulders), g); // entry 50 vanishes
        assert_eq!(f.history.undo_len(), 50);
        f.assert_consistent();
        f.apply(set(Measurement::Height, 1710.0), g); // merges into 49
        assert_eq!(f.history.undo_len(), 50);
        assert_eq!(f.checkpoints(), [0]);
        f.assert_consistent();
        f.push(100);
        assert_eq!(f.checkpoints(), [0, 50]);
        f.assert_consistent();
    }

    #[test]
    fn undo_below_checkpoint_then_new_edit() {
        let mut f = Fixture::new();
        for i in 0..120 {
            f.push(i);
        }
        assert_eq!(f.checkpoints(), [0, 50, 100]);
        for _ in 0..80 {
            f.history.undo(&mut f.doc).unwrap();
        }
        assert_eq!(f.history.undo_len(), 40);
        // Checkpoints above the cursor stay while redo is possible.
        assert_eq!(f.checkpoints(), [0, 50, 100]);
        assert_eq!(f.doc, f.states[40]);
        f.push(1000);
        assert!(!f.history.can_redo());
        assert_eq!(f.history.redo(&mut f.doc), None);
        assert_eq!(f.checkpoints(), [0]);
        f.assert_consistent();
        for i in 0..70 {
            f.push(2000 + i);
        }
        assert_eq!(f.checkpoints(), [0, 50, 100]);
        f.assert_consistent();
    }

    #[test]
    fn undo_to_checkpoint_then_new_edit_keeps_it() {
        let mut f = Fixture::new();
        for i in 0..60 {
            f.push(i);
        }
        for _ in 0..10 {
            f.history.undo(&mut f.doc).unwrap();
        }
        f.push(500);
        assert_eq!(f.checkpoints(), [0, 50]);
        assert_eq!(f.history.undo_len(), 51);
        f.assert_consistent();
    }

    #[test]
    fn new_edit_clears_redo() {
        let mut f = Fixture::new();
        for i in 0..3 {
            f.push(i);
        }
        f.history.undo(&mut f.doc).unwrap();
        f.history.undo(&mut f.doc).unwrap();
        assert_eq!(f.history.redo_len(), 2);
        f.push(10);
        assert_eq!(f.history.redo_len(), 0);
        assert_eq!(f.history.redo_label(), None);
        f.assert_consistent();
    }

    #[test]
    fn cancel_open_gesture() {
        let mut f = Fixture::new();
        f.push(0);
        let before = f.doc.clone();
        let g = GestureId(5);
        f.apply(set(Measurement::Waist, 800.0), Some(g));
        f.apply(set(Measurement::Waist, 810.0), Some(g));
        f.apply(set(Measurement::Hips, 1100.0), Some(g));
        assert_eq!(f.history.undo_len(), 3);
        assert_eq!(f.history.cancel_gesture(&mut f.doc, g), Dirty::AVATAR);
        assert_eq!(f.doc, before);
        assert_eq!(f.history.undo_len(), 1);
        assert!(!f.history.can_redo());
        f.states.truncate(2);
        f.assert_consistent();
        // A second cancel does nothing.
        assert_eq!(f.history.cancel_gesture(&mut f.doc, g), Dirty::NONE);
        assert_eq!(f.history.undo_len(), 1);
    }

    /// "Scarta" after edits on the garment (review M6-a-1 M4): every block from the one
    /// discarded up goes, closed or open, with nothing to redo; a step not applied is refused.
    #[test]
    fn discard_step_reverts_the_blocks_above_it() {
        let mut f = Fixture::new();
        f.push(0);
        let before = f.doc.clone();
        f.apply(set(Measurement::Waist, 800.0), Some(GestureId(5)));
        let garment = f.history.step();
        f.apply(set(Measurement::Hips, 1100.0), Some(GestureId(6)));
        f.history.close_gesture();
        f.push(1);
        f.apply(set(Measurement::Bust, 950.0), Some(GestureId(7)));
        f.history.undo(&mut f.doc).unwrap();
        assert!(f.history.can_redo());
        assert!(f.history.discard_step(&mut f.doc, garment).is_some());
        assert_eq!(f.doc, before);
        assert_eq!(f.history.undo_len(), 1);
        assert!(!f.history.can_redo(), "nothing to redo");
        assert_eq!(f.history.open_gesture(), None);
        f.states.truncate(2);
        f.assert_consistent();
        let (undo, step) = (f.history.undo_len(), f.history.step());
        assert_eq!(f.history.discard_step(&mut f.doc, garment), None);
        assert_eq!(f.history.discard_step(&mut f.doc, 0), None);
        assert_eq!((f.history.undo_len(), f.history.step()), (undo, step));
        assert_eq!(f.doc, before);
    }

    #[test]
    fn cancel_closed_gesture_does_nothing() {
        let g = GestureId(6);
        let close: [fn(&mut Fixture); 5] = [
            |f| f.history.close_gesture(),
            |f| f.push(99),
            |f| {
                f.apply(set(Measurement::Bust, 950.0), Some(GestureId(7)));
            },
            |f| {
                f.history.undo(&mut f.doc).unwrap();
            },
            |f| {
                f.history.undo(&mut f.doc).unwrap();
                f.history.redo(&mut f.doc).unwrap();
            },
        ];
        for close in close {
            let mut f = Fixture::new();
            f.apply(set(Measurement::Waist, 800.0), Some(g));
            close(&mut f);
            let (doc, undo, redo) = (f.doc.clone(), f.history.undo_len(), f.history.redo_len());
            assert_eq!(f.history.cancel_gesture(&mut f.doc, g), Dirty::NONE);
            assert_eq!(f.doc, doc);
            assert_eq!(f.history.undo_len(), undo);
            assert_eq!(f.history.redo_len(), redo);
        }
    }

    #[test]
    fn cancel_across_checkpoint_drops_it() {
        let mut f = Fixture::new();
        for i in 0..49 {
            f.push(i);
        }
        let g = GestureId(8);
        f.apply(set(Measurement::Height, 1700.0), Some(g));
        f.apply(set(Measurement::Hips, 1100.0), Some(g));
        assert_eq!(f.checkpoints(), [0, 50]);
        f.history.cancel_gesture(&mut f.doc, g);
        assert_eq!(f.checkpoints(), [0]);
        assert_eq!(f.doc, f.states[49]);
        f.states.truncate(50);
        f.assert_consistent();
    }

    #[test]
    fn rejected_or_ineffective_edits_change_nothing() {
        let mut f = Fixture::new();
        let g = Some(GestureId(1));
        f.apply(set(Measurement::Waist, 730.0), g);
        f.push(1);
        f.history.undo(&mut f.doc).unwrap();
        let doc = f.doc.clone();
        let spec = Measurement::Waist.spec();
        for (edit, expected) in [
            (
                set(Measurement::Waist, spec.max_mm + 1.0),
                Err(EditError::OutOfRange),
            ),
            (set(Measurement::Waist, f64::NAN), Err(EditError::NotFinite)),
            (
                set(Measurement::Waist, f64::INFINITY),
                Err(EditError::NotFinite),
            ),
            (set(Measurement::Waist, 730.0), Ok(Dirty::NONE)),
        ] {
            for gesture in [None, g, Some(GestureId(2))] {
                assert_eq!(f.history.apply(&mut f.doc, edit.clone(), gesture), expected);
                assert_eq!(f.doc, doc);
                assert_eq!(f.history.undo_len(), 1);
                assert_eq!(f.history.redo_len(), 1);
            }
        }
        f.assert_consistent();
    }

    #[test]
    fn rejected_edit_keeps_gesture_open() {
        let mut f = Fixture::new();
        let g = Some(GestureId(1));
        f.apply(set(Measurement::Waist, 730.0), g);
        assert!(
            f.history
                .apply(&mut f.doc, set(Measurement::Waist, f64::NAN), None)
                .is_err()
        );
        f.apply(set(Measurement::Waist, 740.0), g);
        assert_eq!(f.history.undo_len(), 1);
    }

    #[test]
    fn old_checkpoints_are_discarded() {
        let mut f = Fixture::new();
        for i in 0..420 {
            f.push(i);
        }
        // Taken at 50..=400; kept: 0 and the last seven.
        assert_eq!(f.checkpoints(), [0, 100, 150, 200, 250, 300, 350, 400]);
        assert_eq!(f.checkpoints().len(), MAX_CHECKPOINTS);
        f.assert_consistent();
        while f.history.undo(&mut f.doc).is_some() {
            assert_eq!(f.doc, f.states[f.history.undo_len()]);
        }
        assert_eq!(f.doc, Document::default());
        while f.history.redo(&mut f.doc).is_some() {}
        assert_eq!(f.doc, f.states[420]);
    }

    #[test]
    fn rebuild_clamps_length() {
        let mut f = Fixture::new();
        f.push(0);
        assert_eq!(f.history.rebuild(99), f.states[1]);
    }

    #[test]
    fn failed_inverse_is_repaired() {
        let mut f = Fixture::new();
        for i in 0..5 {
            f.push(i);
        }
        f.history.entries[4].inverse = set(Measurement::Waist, f64::NAN);
        assert_eq!(f.history.undo(&mut f.doc), Some(Dirty::ALL));
        assert_eq!(f.doc, f.states[4]);
        assert!(f.history.take_repaired());
        assert!(!f.history.take_repaired());

        // An inverse without effect also means the document drifted.
        let current = f.doc.avatar.measurements.get(KEYS[3 % KEYS.len()]);
        f.history.entries[3].inverse = set(KEYS[3 % KEYS.len()], current);
        assert_eq!(f.history.undo(&mut f.doc), Some(Dirty::ALL));
        assert_eq!(f.doc, f.states[3]);
        assert!(f.history.take_repaired());

        // Failed forward on redo.
        f.history.entries[3].forward = set(Measurement::Waist, -1.0);
        assert_eq!(f.history.redo(&mut f.doc), Some(Dirty::ALL));
        assert!(f.history.take_repaired());
        assert_eq!(f.history.undo_len(), 4);
    }

    #[test]
    fn failed_inverse_during_cancel_is_repaired() {
        let mut f = Fixture::new();
        f.push(0);
        let g = GestureId(2);
        f.apply(set(Measurement::Waist, 800.0), Some(g));
        f.apply(set(Measurement::Hips, 1100.0), Some(g));
        f.history.entries[1].inverse = set(Measurement::Waist, f64::NAN);
        assert_eq!(f.history.cancel_gesture(&mut f.doc, g), Dirty::ALL);
        assert_eq!(f.doc, f.states[1]);
        assert!(f.history.take_repaired());
        assert_eq!(f.history.undo_len(), 1);
    }

    #[test]
    fn gesture_on_two_keys_is_one_step() {
        let mut f = Fixture::new();
        f.push(0);
        let g = Some(GestureId(1));
        f.apply(set(Measurement::Waist, 730.0), g);
        f.apply(set(Measurement::Hips, 1010.0), g);
        f.apply(set(Measurement::Waist, 740.0), g);
        assert_eq!(f.history.undo_len(), 4);
        assert_eq!(f.history.undo_steps(), 2);
        f.assert_consistent();

        assert_eq!(f.undo(), Dirty::AVATAR);
        assert_eq!(f.doc, f.states[1]);
        assert_eq!(f.history.undo_len(), 1);
        assert_eq!((f.history.undo_steps(), f.history.redo_steps()), (1, 1));
        assert_eq!(f.history.redo_len(), 3);
        assert_eq!(
            f.history.redo_label(),
            Some(EditLabel::SetMeasurement {
                key: Measurement::Waist
            })
        );
        f.assert_consistent();

        assert_eq!(f.redo(), Dirty::AVATAR);
        assert_eq!(f.doc, f.states[4]);
        assert_eq!((f.history.undo_steps(), f.history.redo_steps()), (2, 0));
        f.assert_consistent();

        assert_eq!(f.undo(), Dirty::AVATAR);
        assert_eq!(f.undo(), Dirty::AVATAR);
        assert_eq!(f.doc, Document::default());
        assert_eq!(f.history.undo(&mut f.doc), None);
        assert_eq!((f.history.undo_steps(), f.history.redo_steps()), (0, 2));
    }

    #[test]
    fn redo_restores_the_whole_block_and_closes_it() {
        let mut f = Fixture::new();
        let g = GestureId(2);
        f.apply(set(Measurement::Waist, 730.0), Some(g));
        f.apply(set(Measurement::Hips, 1010.0), Some(g));
        f.push(5);
        f.undo();
        f.undo();
        assert_eq!(f.doc, Document::default());
        assert_eq!((f.history.redo_len(), f.history.redo_steps()), (3, 2));

        assert_eq!(f.redo(), Dirty::AVATAR);
        assert_eq!(f.doc, f.states[2]);
        assert_eq!(f.history.undo_len(), 2);
        // The redone block is closed: not cancellable, and the same id starts a new block
        // (which clears the redo stack).
        assert_eq!(f.history.cancel_gesture(&mut f.doc, g), Dirty::NONE);
        assert_eq!(f.doc, f.states[2]);
        f.apply(set(Measurement::Hips, 1020.0), Some(g));
        assert_eq!(f.history.undo_len(), 3);
        assert_eq!((f.history.undo_steps(), f.history.redo_steps()), (2, 0));
        f.assert_consistent();
        f.undo();
        assert_eq!(f.doc, f.states[2]);
    }

    #[test]
    fn close_gesture_then_same_id_opens_a_new_block() {
        let mut f = Fixture::new();
        let g = GestureId(3);
        f.history.close_gesture(); // Nothing open: no effect.
        f.apply(set(Measurement::Waist, 730.0), Some(g));
        f.history.close_gesture();
        // Same key and same id, but no merge: a new block.
        f.apply(set(Measurement::Waist, 740.0), Some(g));
        f.apply(set(Measurement::Hips, 1010.0), Some(g));
        assert_eq!(f.history.undo_len(), 3);
        assert_eq!(f.history.undo_steps(), 2);
        f.assert_consistent();
        // Only the new block is open, so only it is cancelled.
        assert_eq!(f.history.cancel_gesture(&mut f.doc, g), Dirty::AVATAR);
        assert_eq!(f.doc, f.states[1]);
        assert_eq!(f.history.undo_steps(), 1);
        f.states.truncate(2);
        f.assert_consistent();

        f.apply(set(Measurement::Waist, 750.0), Some(g));
        f.history.close_gesture();
        assert_eq!(f.history.cancel_gesture(&mut f.doc, g), Dirty::NONE);
        assert_eq!(f.history.undo_steps(), 2);
        f.undo();
        assert_eq!(f.doc, f.states[1]);
    }

    #[test]
    fn undo_gesture_after_merges() {
        let mut f = Fixture::new();
        let g = Some(GestureId(4));
        for (key, v) in [
            (Measurement::Waist, 730.0),
            (Measurement::Waist, 740.0),
            (Measurement::Hips, 1010.0),
            (Measurement::Hips, 1020.0),
            (Measurement::Waist, 750.0),
            (Measurement::Waist, 760.0),
        ] {
            f.apply(set(key, v), g);
        }
        assert_eq!(f.history.undo_len(), 3);
        assert_eq!(f.history.undo_steps(), 1);
        f.assert_consistent();
        f.undo();
        assert_eq!(f.doc, Document::default());
        f.redo();
        let m = &f.doc.avatar.measurements;
        assert_eq!(m.get(Measurement::Waist), 760.0);
        assert_eq!(m.get(Measurement::Hips), 1020.0);
        f.assert_consistent();
    }

    #[test]
    fn block_across_checkpoint_boundary() {
        let mut f = Fixture::new();
        for i in 0..48 {
            f.push(i);
        }
        let g = Some(GestureId(5));
        f.apply(set(Measurement::Height, 1700.0), g); // 48
        f.apply(set(Measurement::Hips, 1100.0), g); // 49
        f.apply(set(Measurement::Shoulders, 420.0), g); // 50, checkpoint at 50
        f.apply(set(Measurement::Shoulders, 425.0), g); // merges into 50
        f.apply(set(Measurement::Waist, 800.0), g); // 51
        assert_eq!(f.history.undo_len(), 52);
        assert_eq!(f.history.undo_steps(), 49);
        assert_eq!(f.checkpoints(), [0, 50]);
        f.assert_consistent();

        f.undo();
        assert_eq!(f.history.undo_len(), 48);
        assert_eq!(f.doc, f.states[48]);
        // The checkpoint inside the block stays while the block can be redone.
        assert_eq!(f.checkpoints(), [0, 50]);
        f.assert_consistent();
        f.redo();
        assert_eq!(f.history.undo_len(), 52);
        assert_eq!(f.doc, f.states[52]);
        f.assert_consistent();

        f.undo();
        f.push(100);
        assert_eq!(f.checkpoints(), [0]);
        assert_eq!(f.history.undo_steps(), 49);
        f.assert_consistent();
    }

    #[test]
    fn failed_edit_inside_block_is_repaired_at_its_boundary() {
        let mut f = Fixture::new();
        f.push(0);
        let g = Some(GestureId(6));
        f.apply(set(Measurement::Height, 1700.0), g);
        f.apply(set(Measurement::Hips, 1100.0), g);
        f.apply(set(Measurement::Shoulders, 420.0), g);
        let hips_before = f.states[2].avatar.measurements.get(Measurement::Hips);

        // Behind the history's back: the inverse of the middle entry has no effect.
        f.doc.apply(&set(Measurement::Hips, hips_before)).unwrap();
        assert_eq!(f.undo(), Dirty::ALL);
        assert!(f.history.take_repaired());
        assert_eq!(f.history.undo_len(), 1);
        assert_eq!(f.doc, f.states[1]);
        f.assert_consistent();

        // Same for redo: the forward of the middle entry has no effect.
        f.doc.apply(&set(Measurement::Hips, 1100.0)).unwrap();
        assert_eq!(f.redo(), Dirty::ALL);
        assert!(f.history.take_repaired());
        assert_eq!(f.history.undo_len(), 4);
        assert_eq!(f.doc, f.states[4]);
        f.assert_consistent();

        // A rejected inverse on the first entry of the block.
        f.history.entries[1].inverse = set(Measurement::Height, f64::NAN);
        assert_eq!(f.undo(), Dirty::ALL);
        assert!(f.history.take_repaired());
        assert_eq!(f.doc, f.states[1]);
    }

    #[test]
    fn block_label_is_the_one_given_with_its_first_edit() {
        let mut f = Fixture::new();
        let label = |key| EditLabel::SetMeasurement { key };
        let g = Some(GestureId(7));
        let first = Some(label(Measurement::Bust));
        f.history
            .apply_labeled(&mut f.doc, set(Measurement::Waist, 730.0), g, first)
            .unwrap();
        f.history
            .apply_labeled(
                &mut f.doc,
                set(Measurement::Hips, 1010.0),
                g,
                Some(label(Measurement::ArmLength)),
            )
            .unwrap();
        f.history
            .apply_labeled(&mut f.doc, set(Measurement::Height, 1700.0), g, None)
            .unwrap();
        assert_eq!(f.history.undo_label(), first);

        // Without a label, a block takes the label of its first edit.
        f.history
            .apply(&mut f.doc, set(Measurement::Rise, 300.0), None)
            .unwrap();
        assert_eq!(f.history.undo_label(), Some(label(Measurement::Rise)));
        f.history.undo(&mut f.doc);
        assert_eq!(f.history.redo_label(), Some(label(Measurement::Rise)));
        assert_eq!(f.history.undo_label(), first);
        f.history.undo(&mut f.doc);
        assert_eq!(f.history.redo_label(), first);

        // A block emptied by a drag back keeps its label for the edits that follow.
        let g = Some(GestureId(8));
        let start = f.doc.avatar.measurements.get(Measurement::Rise);
        let opening = Some(label(Measurement::Underbust));
        f.history
            .apply_labeled(&mut f.doc, set(Measurement::Rise, 300.0), g, opening)
            .unwrap();
        f.history
            .apply(&mut f.doc, set(Measurement::Rise, start), g)
            .unwrap();
        assert_eq!(f.history.undo_len(), 0);
        f.history
            .apply_labeled(
                &mut f.doc,
                set(Measurement::Rise, 310.0),
                g,
                Some(label(Measurement::ArmLength)),
            )
            .unwrap();
        assert_eq!(f.history.undo_label(), opening);
        assert_eq!(f.history.undo_steps(), 1);
    }

    #[test]
    fn emptied_block_is_still_one_step() {
        let mut f = Fixture::new();
        f.push(0);
        let g = Some(GestureId(9));
        let hips = f.doc.avatar.measurements.get(Measurement::Hips);
        f.apply(set(Measurement::Waist, 730.0), g);
        f.apply(set(Measurement::Hips, 1010.0), g);
        f.apply(set(Measurement::Hips, hips), g); // the Hips entry vanishes
        f.apply(set(Measurement::Waist, 720.5), g); // merges into the Waist entry
        f.apply(set(Measurement::Bust, 950.0), g);
        assert_eq!(f.history.undo_len(), 3);
        assert_eq!(f.history.undo_steps(), 2);
        f.assert_consistent();
        f.undo();
        assert_eq!(f.doc, f.states[1]);
        f.assert_consistent();
    }
    /// The identity of the step and of the document loaded (review M5-2, N2): new at every
    /// block, never given twice, brought back by undo and redo; a drag keeps it.
    #[test]
    fn steps_and_loads_have_their_identity() {
        let mut f = Fixture::new();
        assert_eq!((f.history.step(), f.history.loaded()), (0, 0));
        let g = Some(GestureId(1));
        f.apply(set(Measurement::Waist, 730.0), g);
        f.apply(set(Measurement::Waist, 740.0), g);
        assert_eq!((f.history.step(), f.history.loaded()), (1, 0));
        f.history.close_gesture();
        let mut other = Document::default();
        other
            .apply(&set(Measurement::Hips, 1010.0))
            .expect("in range")
            .expect("a change");
        f.apply(
            Edit::ReplaceDocument {
                doc: Box::new(other),
            },
            None,
        );
        assert_eq!((f.history.step(), f.history.loaded()), (2, 2));
        f.apply(set(Measurement::Bust, 900.0), None);
        assert_eq!((f.history.step(), f.history.loaded()), (3, 2));
        // Undo the edit, then the load: back to the steps before.
        f.history.undo(&mut f.doc).unwrap();
        assert_eq!((f.history.step(), f.history.loaded()), (2, 2));
        f.history.undo(&mut f.doc).unwrap();
        assert_eq!((f.history.step(), f.history.loaded()), (1, 0));
        f.history.redo(&mut f.doc).unwrap();
        assert_eq!((f.history.step(), f.history.loaded()), (2, 2));
        // A new edit after an undo is a new step, not the one undone.
        f.history.undo(&mut f.doc).unwrap();
        f.apply(set(Measurement::Bust, 910.0), None);
        assert_eq!((f.history.step(), f.history.loaded()), (4, 0));
        // A drag back to where it started is the step before.
        let g = Some(GestureId(2));
        f.apply(set(Measurement::Hips, 1020.0), g);
        assert_eq!(f.history.step(), 5);
        f.apply(
            set(Measurement::Hips, Measurement::Hips.spec().initial_mm),
            g,
        );
        assert_eq!(f.history.step(), 4);
    }
}
