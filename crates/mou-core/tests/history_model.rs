//! Model-based test of the undo history.
//!
//! The model is deliberately naive: it stores every document state as a plain array of
//! values and never computes an inverse; each entry carries the id of its block, and undo and
//! redo walk entry by entry until the id changes. After every step the real history
//! (inverses, merging, blocks, checkpoints) must agree with it.
//!
//! The values are the measurements and, last, the tailoring form (M2-F03), kept as `f64`.

use mou_core::{
    AvatarSpec, DEFAULT_FORM, Dirty, Document, Edit, EditError, EditLabel, GestureId, History,
    Measurement, Measurements,
};
use proptest::prelude::*;

/// The measurements in index order, then the form.
type Values = [f64; Measurement::COUNT + 1];

/// What an edit sets: a measurement or the form.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Key {
    Measurement(Measurement),
    Form,
}

impl Key {
    fn index(self) -> usize {
        match self {
            Self::Measurement(key) => key.index(),
            Self::Form => Measurement::COUNT,
        }
    }

    fn range(self) -> (f64, f64) {
        match self {
            Self::Measurement(key) => (key.spec().min_mm, key.spec().max_mm),
            Self::Form => (0.0, 1.0),
        }
    }

    fn label(self) -> EditLabel {
        match self {
            Self::Measurement(key) => EditLabel::SetMeasurement { key },
            Self::Form => EditLabel::SetForm,
        }
    }

    #[allow(clippy::cast_possible_truncation)]
    fn edit(self, value: f64) -> Edit {
        match self {
            Self::Measurement(key) => Edit::SetMeasurement {
                key,
                value_mm: value,
            },
            // The values of the form are `f32` (`form_of`): exact.
            Self::Form => Edit::SetForm {
                amount: value as f32,
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum ValueSel {
    /// Index into `[min, initial, midpoint, max, min + 1]`.
    Valid(usize),
    Above,
    Below,
    Nan,
    Infinite,
}

#[derive(Clone, Debug)]
enum Op {
    Edit {
        key: Measurement,
        value: ValueSel,
        gesture: Option<u32>,
        /// Key of the label given with the edit, if any.
        label: Option<Measurement>,
    },
    /// `SetForm`, as the switch "Manichino" (or a future slider) sends it.
    Form {
        value: ValueSel,
        gesture: Option<u32>,
        /// Key of the label given with the edit, if any.
        label: Option<Measurement>,
    },
    Cancel(u32),
    Close,
    Undo,
    Redo,
}

fn value_of(key: Measurement, sel: ValueSel) -> f64 {
    let s = key.spec();
    match sel {
        ValueSel::Valid(i) => [
            s.min_mm,
            s.initial_mm,
            f64::midpoint(s.min_mm, s.max_mm),
            s.max_mm,
            s.min_mm + 1.0,
        ][i],
        ValueSel::Above => s.max_mm + 0.5,
        ValueSel::Below => s.min_mm - 0.5,
        ValueSel::Nan => f64::NAN,
        ValueSel::Infinite => f64::INFINITY,
    }
}

/// A form: the two of the switch, values in between, outside `[0, 1]` and not a number.
fn form_of(sel: ValueSel) -> f64 {
    match sel {
        ValueSel::Valid(i) => f64::from([0.0_f32, 1.0, 0.5, 0.25, 0.75][i]),
        ValueSel::Above => 1.5,
        ValueSel::Below => -0.5,
        ValueSel::Nan => f64::NAN,
        ValueSel::Infinite => f64::INFINITY,
    }
}

fn value_sel() -> impl Strategy<Value = ValueSel> {
    prop_oneof![
        12 => (0..5usize).prop_map(ValueSel::Valid),
        1 => Just(ValueSel::Above),
        1 => Just(ValueSel::Below),
        1 => Just(ValueSel::Nan),
        1 => Just(ValueSel::Infinite),
    ]
}

/// Mostly no label, so that most blocks take the label of their first edit.
fn label() -> impl Strategy<Value = Option<Measurement>> {
    prop::option::weighted(0.2, prop::sample::select(Measurement::ALL.to_vec()))
}

fn op(edit_weight: u32) -> impl Strategy<Value = Op> {
    let key = prop::sample::select(vec![
        Measurement::Waist,
        Measurement::Hips,
        Measurement::Bust,
        Measurement::ArmLength,
    ]);
    let gesture = || prop_oneof![Just(None), (0..3u32).prop_map(Some)];
    prop_oneof![
        edit_weight => (key, value_sel(), gesture(), label()).prop_map(
            |(key, value, gesture, label)| Op::Edit { key, value, gesture, label }
        ),
        edit_weight / 4 + 1 => (value_sel(), gesture(), label()).prop_map(
            |(value, gesture, label)| Op::Form { value, gesture, label }
        ),
        1 => (0..3u32).prop_map(Op::Cancel),
        1 => Just(Op::Close),
        2 => Just(Op::Undo),
        2 => Just(Op::Redo),
    ]
}

#[allow(clippy::cast_possible_truncation)]
fn to_document(values: &Values) -> Document {
    let mut measurements = [0.0; Measurement::COUNT];
    measurements.copy_from_slice(&values[..Measurement::COUNT]);
    Document {
        avatar: AvatarSpec {
            base: Document::default().avatar.base,
            measurements: Measurements::from_array(measurements).expect("model values are valid"),
            form: values[Measurement::COUNT] as f32,
        },
        ..Document::default()
    }
}

fn initial_values() -> Values {
    let mut values = [f64::from(DEFAULT_FORM); Measurement::COUNT + 1];
    for key in Measurement::ALL {
        values[key.index()] = key.spec().initial_mm;
    }
    values
}

/// The open block: gesture, index of its first entry, block id and label.
#[derive(Clone, Copy)]
struct Open {
    gesture: u32,
    start: usize,
    block: u64,
    label: EditLabel,
}

struct Model {
    /// `states[k]`: values after the first `k` entries.
    states: Vec<Values>,
    /// Key of each entry.
    keys: Vec<Key>,
    /// Block id of each entry; ids are never reused.
    blocks: Vec<u64>,
    /// Label of the block of each entry.
    labels: Vec<EditLabel>,
    undo_len: usize,
    open: Option<Open>,
    next_block: u64,
}

impl Model {
    fn new() -> Self {
        Self {
            states: vec![initial_values()],
            keys: Vec::new(),
            blocks: Vec::new(),
            labels: Vec::new(),
            undo_len: 0,
            open: None,
            next_block: 0,
        }
    }

    fn current(&self) -> &Values {
        &self.states[self.undo_len]
    }

    fn len(&self) -> usize {
        self.keys.len()
    }

    fn edit(
        &mut self,
        key: Key,
        value: f64,
        gesture: Option<u32>,
        label: Option<EditLabel>,
    ) -> Result<Dirty, EditError> {
        let (min, max) = key.range();
        if !value.is_finite() {
            return Err(EditError::NotFinite);
        }
        if value < min || value > max {
            return Err(EditError::OutOfRange);
        }
        let mut next = *self.current();
        if next[key.index()].to_bits() == value.to_bits() {
            return Ok(Dirty::NONE);
        }
        next[key.index()] = value;

        let joined = self.open.filter(|o| Some(o.gesture) == gesture);
        let merges =
            joined.is_some_and(|o| self.undo_len > o.start && self.keys[self.undo_len - 1] == key);
        if merges {
            self.states[self.undo_len] = next;
            let bits = |v: &Values| v.map(f64::to_bits);
            if bits(&self.states[self.undo_len]) == bits(&self.states[self.undo_len - 1]) {
                self.states.pop();
                self.keys.pop();
                self.blocks.pop();
                self.labels.pop();
                self.undo_len -= 1;
            }
            return Ok(Dirty::AVATAR);
        }

        self.states.truncate(self.undo_len + 1);
        self.keys.truncate(self.undo_len);
        self.blocks.truncate(self.undo_len);
        self.labels.truncate(self.undo_len);
        let (block, label) = if let Some(open) = joined {
            (open.block, open.label)
        } else {
            let block = self.next_block;
            self.next_block += 1;
            let label = label.unwrap_or(key.label());
            self.open = gesture.map(|gesture| Open {
                gesture,
                start: self.undo_len,
                block,
                label,
            });
            (block, label)
        };
        self.states.push(next);
        self.keys.push(key);
        self.blocks.push(block);
        self.labels.push(label);
        self.undo_len += 1;
        Ok(Dirty::AVATAR)
    }

    fn cancel(&mut self, gesture: u32) -> Dirty {
        let Some(open) = self.open.filter(|o| o.gesture == gesture) else {
            return Dirty::NONE;
        };
        self.open = None;
        let changed = open.start < self.undo_len;
        self.states.truncate(open.start + 1);
        self.keys.truncate(open.start);
        self.blocks.truncate(open.start);
        self.labels.truncate(open.start);
        self.undo_len = open.start;
        if changed { Dirty::AVATAR } else { Dirty::NONE }
    }

    fn close(&mut self) {
        self.open = None;
    }

    /// A refused undo or redo changes nothing, not even the open block.
    fn undo(&mut self) -> Option<Dirty> {
        let block = self.blocks[..self.undo_len].last().copied()?;
        while self.undo_len > 0 && self.blocks[self.undo_len - 1] == block {
            self.undo_len -= 1;
        }
        self.open = None;
        Some(Dirty::AVATAR)
    }

    fn redo(&mut self) -> Option<Dirty> {
        let block = self.blocks.get(self.undo_len).copied()?;
        while self.undo_len < self.len() && self.blocks[self.undo_len] == block {
            self.undo_len += 1;
        }
        self.open = None;
        Some(Dirty::AVATAR)
    }

    /// Number of blocks among `entries`.
    fn steps(entries: &[u64]) -> usize {
        let mut blocks = entries.to_vec();
        blocks.dedup();
        blocks.len()
    }

    fn undo_steps(&self) -> usize {
        Self::steps(&self.blocks[..self.undo_len])
    }

    fn redo_steps(&self) -> usize {
        Self::steps(&self.blocks[self.undo_len..])
    }
}

/// Applies `ops` to both the history and the model, comparing them after every step.
/// With `rebuild_all`, every state is rebuilt after every step, not only the current one.
fn run(ops: &[Op], rebuild_all: bool) -> Result<(), TestCaseError> {
    let mut doc = Document::default();
    let mut history = History::new(&doc);
    let mut model = Model::new();

    for (step, op) in ops.iter().enumerate() {
        match *op {
            Op::Edit {
                key: _,
                value,
                gesture,
                label,
            }
            | Op::Form {
                value,
                gesture,
                label,
            } => {
                let (key, value) = match *op {
                    Op::Edit { key, .. } => (Key::Measurement(key), value_of(key, value)),
                    _ => (Key::Form, form_of(value)),
                };
                let label = label.map(|key| EditLabel::SetMeasurement { key });
                let expected = model.edit(key, value, gesture, label);
                let edit = key.edit(value);
                let gesture = gesture.map(GestureId);
                // `apply` is `apply_labeled` without a label: exercise both.
                let got = match label {
                    Some(_) => history.apply_labeled(&mut doc, edit, gesture, label),
                    None => history.apply(&mut doc, edit, gesture),
                };
                prop_assert_eq!(got, expected, "step {} {:?}", step, op);
            }
            Op::Cancel(g) => {
                let expected = model.cancel(g);
                prop_assert_eq!(
                    history.cancel_gesture(&mut doc, GestureId(g)),
                    expected,
                    "step {}",
                    step
                );
            }
            Op::Close => {
                model.close();
                history.close_gesture();
            }
            Op::Undo => {
                let expected = model.undo();
                prop_assert_eq!(history.undo(&mut doc), expected, "step {}", step);
            }
            Op::Redo => {
                let expected = model.redo();
                prop_assert_eq!(history.redo(&mut doc), expected, "step {}", step);
            }
        }

        let current = to_document(model.current());
        prop_assert_eq!(&doc, &current, "step {} {:?}", step, op);
        prop_assert_eq!(history.can_undo(), model.undo_len > 0);
        prop_assert_eq!(history.can_redo(), model.undo_len < model.len());
        prop_assert_eq!(history.undo_len(), model.undo_len);
        prop_assert_eq!(history.redo_len(), model.len() - model.undo_len);
        prop_assert_eq!(history.undo_steps(), model.undo_steps(), "step {}", step);
        prop_assert_eq!(history.redo_steps(), model.redo_steps(), "step {}", step);
        prop_assert_eq!(
            history.undo_label(),
            model.labels[..model.undo_len].last().copied()
        );
        prop_assert_eq!(
            history.redo_label(),
            model.labels.get(model.undo_len).copied()
        );
        prop_assert_eq!(
            &history.rebuild(model.undo_len),
            &current,
            "rebuild at step {}",
            step
        );
        prop_assert!(
            !history.take_repaired(),
            "unexpected repair at step {}",
            step
        );
        if rebuild_all {
            check_all_states(&history, &model)?;
        }
    }
    check_all_states(&history, &model)
}

/// Every state, including the redo stack, is reconstructible from the checkpoints.
fn check_all_states(history: &History, model: &Model) -> Result<(), TestCaseError> {
    for (k, values) in model.states.iter().enumerate() {
        prop_assert_eq!(&history.rebuild(k), &to_document(values), "rebuild({})", k);
    }
    Ok(())
}

/// `len` effective edits without gesture, to bring the history close to a checkpoint.
fn plain_prefix(len: usize) -> Vec<Op> {
    const KEYS: [Measurement; 4] = [
        Measurement::Waist,
        Measurement::Hips,
        Measurement::Bust,
        Measurement::ArmLength,
    ];
    // Each key cycles through the five valid values, so every edit has an effect.
    (0..len)
        .map(|i| Op::Edit {
            key: KEYS[i % 4],
            value: ValueSel::Valid((i / 4) % 5),
            gesture: None,
            label: None,
        })
        .collect()
}

/// Gesture-heavy operations on three keys and the form: multi-key blocks, many merges, drags back to
/// the start, cancels, closes, and undo and redo of whole blocks.
fn gesture_op() -> impl Strategy<Value = Op> {
    let key = prop::sample::select(vec![
        Measurement::Waist,
        Measurement::Hips,
        Measurement::Bust,
    ]);
    let gesture = || prop_oneof![1 => Just(None), 6 => (0..2u32).prop_map(Some)];
    prop_oneof![
        10 => (key, (0..5usize).prop_map(ValueSel::Valid), gesture(), label()).prop_map(
            |(key, value, gesture, label)| Op::Edit { key, value, gesture, label }
        ),
        3 => ((0..5usize).prop_map(ValueSel::Valid), gesture(), label()).prop_map(
            |(value, gesture, label)| Op::Form { value, gesture, label }
        ),
        2 => (0..2u32).prop_map(Op::Cancel),
        1 => Just(Op::Close),
        2 => Just(Op::Undo),
        2 => Just(Op::Redo),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn history_matches_model(ops in prop::collection::vec(op(6), 1..300)) {
        run(&ops, false)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Gestures right around the checkpoint at 50 entries, rebuilding every state each step.
    #[test]
    fn checkpoint_boundary_matches_model(
        prefix in 44..56usize,
        tail in prop::collection::vec(gesture_op(), 1..40),
    ) {
        let mut ops = plain_prefix(prefix);
        ops.extend(tail);
        run(&ops, true)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Mostly edits: histories several hundred entries long, crossing many checkpoints and
    /// discarding old ones.
    #[test]
    fn long_history_matches_model(ops in prop::collection::vec(op(30), 1500..2500)) {
        run(&ops, false)?;
    }
}

fn edit(key: Measurement, value: usize, gesture: Option<u32>) -> Op {
    Op::Edit {
        key,
        value: ValueSel::Valid(value),
        gesture,
        label: None,
    }
}

/// The cases shrunk in `history_model.proptest-regressions`, pinned here because changing
/// the strategies changes what their seeds generate.
#[test]
fn past_regressions() {
    use Measurement::{Bust, Hips, Waist};
    let cases = [
        // Merge then a second key in the same gesture.
        vec![
            edit(Bust, 2, Some(2)),
            edit(Bust, 1, Some(2)),
            edit(Waist, 0, Some(2)),
        ],
        // A multi-key gesture just above the checkpoint at 50, after undos below it.
        {
            let mut ops = plain_prefix(47);
            ops.extend([
                edit(Waist, 2, None),
                edit(Waist, 0, None),
                Op::Undo,
                Op::Undo,
                edit(Hips, 2, None),
                edit(Waist, 3, None),
                edit(Waist, 2, None),
                edit(Hips, 4, None),
                edit(Waist, 1, Some(1)),
                edit(Hips, 0, Some(1)),
                edit(Hips, 4, Some(1)),
                edit(Waist, 0, Some(1)),
            ]);
            ops
        },
    ];
    for ops in cases {
        run(&ops, true).unwrap();
    }
}

/// A block of several keys across the checkpoint at 50, undone, redone, cancelled and
/// reopened with the same id after a close.
#[test]
fn block_across_checkpoint() {
    use Measurement::{Bust, Hips, Waist};
    for prefix in 46..51 {
        let mut ops = plain_prefix(prefix);
        ops.extend([
            edit(Waist, 2, Some(0)),
            edit(Hips, 2, Some(0)),
            edit(Bust, 2, Some(0)),
            edit(Waist, 3, Some(0)),
            edit(Hips, 3, Some(0)),
            Op::Undo,
            Op::Redo,
            Op::Undo,
            edit(Waist, 4, Some(0)),
            edit(Bust, 4, Some(0)),
            Op::Close,
            edit(Hips, 4, Some(0)),
            edit(Bust, 3, Some(0)),
            Op::Cancel(0),
            Op::Undo,
            Op::Undo,
            Op::Redo,
        ]);
        run(&ops, true).unwrap();
    }
}

fn form(value: usize, gesture: Option<u32>) -> Op {
    Op::Form {
        value: ValueSel::Valid(value),
        gesture,
        label: None,
    }
}

/// The form (M2-F03): a gesture that switches it off and on and back is one step, merged
/// with nothing else; dragged back to where it started it leaves no step; between
/// measurements of one gesture it is a step of the block; invalid values change nothing.
#[test]
fn form_edits_match_model() {
    use Measurement::{Hips, Waist};
    let cases = [
        vec![
            form(0, Some(1)),
            form(1, Some(1)),
            form(0, Some(1)),
            Op::Undo,
            Op::Redo,
        ],
        vec![form(0, Some(1)), form(1, Some(1)), Op::Undo, Op::Redo],
        vec![
            edit(Waist, 2, Some(0)),
            form(2, Some(0)),
            form(0, Some(0)),
            edit(Hips, 2, Some(0)),
            form(3, Some(0)),
            Op::Undo,
            Op::Redo,
            Op::Cancel(0),
        ],
        vec![
            form(0, None),
            Op::Form {
                value: ValueSel::Above,
                gesture: Some(2),
                label: None,
            },
            Op::Form {
                value: ValueSel::Nan,
                gesture: None,
                label: Some(Waist),
            },
            Op::Undo,
        ],
    ];
    for ops in cases {
        run(&ops, true).unwrap();
    }
    {
        let mut ops = plain_prefix(48);
        ops.extend([
            form(2, Some(3)),
            form(0, Some(3)),
            edit(Waist, 1, Some(3)),
            form(4, Some(3)),
            Op::Undo,
            Op::Redo,
        ]);
        run(&ops, true).unwrap();
    }
}

/// A gesture that writes several settings at every frame (the opening of a hem on every
/// piece of its line, M3-T24): one entry per key whatever the frames, below other settings;
/// an edit of another kind in between stops it; back to the start leaves nothing; one undo
/// step, undone and redone exactly.
#[test]
fn settings_of_one_gesture_merge_by_key() {
    let golden = include_str!("../../../tests/golden/gonna/project.json");
    let initial: Document = serde_json::from_str(golden).expect("a golden document");
    let mut doc = initial.clone();
    let mut history = History::new(&doc);
    let pieces: Vec<_> = doc.pieces.ids().to_vec();
    assert!(pieces.len() >= 2, "two pieces");
    let curve = doc.lines.curve_ids()[0];
    let spread = |piece, ratio: f64| Edit::SetEdgeSpread {
        edge: mou_core::EdgeKey { piece, curve },
        ratio: Some(ratio),
    };
    let drop0 = doc.edges.drop(curve);
    let g = Some(GestureId(1));
    for frame in 1..=50 {
        let r = 1.0 + 0.01 * f64::from(frame);
        for &piece in &pieces[..2] {
            history.apply(&mut doc, spread(piece, r), g).expect("valid");
        }
        let drop = Edit::SetCurveDrop {
            curve,
            mm: f64::from(frame),
        };
        history.apply(&mut doc, drop, g).expect("valid");
        assert_eq!(history.undo_len(), 3, "frame {frame}: one entry per key");
        assert_eq!(history.undo_steps(), 1);
        assert!(history.verify(&doc), "frame {frame}");
    }
    let last = doc.clone();
    // Back to where it started: every entry goes.
    for &piece in &pieces[..2] {
        history
            .apply(&mut doc, spread(piece, 1.0), g)
            .expect("valid");
    }
    let drop = Edit::SetCurveDrop { curve, mm: drop0 };
    history.apply(&mut doc, drop, g).expect("valid");
    assert_eq!(history.undo_len(), 0, "back to the start: nothing to undo");
    assert_eq!(doc, initial);
    // Out again, the gesture closed: one step.
    for &piece in &pieces[..2] {
        history
            .apply(&mut doc, spread(piece, 1.5), g)
            .expect("valid");
        history
            .apply(&mut doc, spread(piece, 1.6), g)
            .expect("valid");
    }
    history.close_gesture();
    assert_eq!((history.undo_len(), history.undo_steps()), (2, 1));
    let opened = doc.clone();
    assert_ne!(opened, last);
    history.undo(&mut doc).expect("a step");
    assert_eq!(doc, initial, "undone");
    history.redo(&mut doc).expect("a step");
    assert_eq!(doc, opened, "redone");
    // A measurement in between: the setting above it does not merge below it.
    let g = Some(GestureId(2));
    history
        .apply(&mut doc, spread(pieces[0], 2.0), g)
        .expect("valid");
    let waist = Edit::SetMeasurement {
        key: Measurement::Waist,
        value_mm: doc.avatar.measurements.get(Measurement::Waist) + 5.0,
    };
    history.apply(&mut doc, waist, g).expect("valid");
    history
        .apply(&mut doc, spread(pieces[0], 2.5), g)
        .expect("valid");
    history
        .apply(&mut doc, spread(pieces[1], 2.5), g)
        .expect("valid");
    history
        .apply(&mut doc, spread(pieces[0], 3.0), g)
        .expect("valid");
    assert_eq!(history.undo_len(), 2 + 4, "spread, waist, spread, spread");
    assert!(history.verify(&doc));
    history.undo(&mut doc).expect("a step");
    assert_eq!(doc, opened, "the second gesture undone");
}

/// Runs `ops` on a history with no model, ignoring what they return: a history of any shape.
fn drive(ops: &[Op]) -> (Document, History) {
    let mut doc = Document::default();
    let mut history = History::new(&doc);
    drive_on(&mut doc, &mut history, ops);
    (doc, history)
}

/// Runs `ops` on `history` and `doc`, ignoring what they return.
fn drive_on(doc: &mut Document, history: &mut History, ops: &[Op]) {
    for op in ops {
        match *op {
            Op::Edit {
                key,
                value,
                gesture,
                ..
            } => {
                let _ = history.apply(
                    doc,
                    Key::Measurement(key).edit(value_of(key, value)),
                    gesture.map(GestureId),
                );
            }
            Op::Form { value, gesture, .. } => {
                let _ = history.apply(doc, Key::Form.edit(form_of(value)), gesture.map(GestureId));
            }
            Op::Cancel(g) => {
                history.cancel_gesture(doc, GestureId(g));
            }
            Op::Close => history.close_gesture(),
            Op::Undo => {
                history.undo(doc);
            }
            Op::Redo => {
                history.redo(doc);
            }
        }
    }
}

/// What the history says of itself.
fn state(history: &History) -> (u32, u32, usize, Option<EditLabel>) {
    (
        history.step(),
        history.loaded(),
        history.undo_steps(),
        history.undo_label(),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// The garment of a sketch (M6-T06): a whole document in place of the current one, in the
    /// open block of the gesture of the sketch, labelled `drawGarment`, a load of its own.
    /// Kept, one undo brings back the document before exactly, and redo the garment; discarded,
    /// the history is as before with nothing to redo. A second garment of the same gesture
    /// after the first was discarded is again one step.
    #[test]
    fn a_garment_is_one_step_kept_or_discarded(
        ops in prop::collection::vec(op(6), 0..120),
        ease in 1u8..40,
        keep in any::<bool>(),
        again in any::<bool>(),
    ) {
        let (mut doc, mut history) = drive(&ops);
        // The garment starts from a closed history: the engine closes what was open.
        history.close_gesture();
        let before = doc.clone();
        let was = state(&history);
        let mut garment = Document::new_project();
        garment.avatar = before.avatar;
        garment.fit.ease_mm = f32::from(ease);
        let sketch = GestureId(77);
        let put = |doc: &mut Document, history: &mut History| {
            history.apply_labeled(
                doc,
                Edit::ReplaceDocument { doc: Box::new(garment.clone()) },
                Some(sketch),
                Some(EditLabel::DrawGarment),
            )
        };
        prop_assert_eq!(put(&mut doc, &mut history), Ok(Dirty::ALL));
        if again {
            // "Cambia la frase": the first is discarded, the second put in the same gesture.
            history.cancel_gesture(&mut doc, sketch);
            prop_assert_eq!(&doc, &before);
            prop_assert_eq!(put(&mut doc, &mut history), Ok(Dirty::ALL));
        }
        prop_assert_eq!(&doc, &garment);
        prop_assert_eq!(history.undo_steps(), was.2 + 1, "one step");
        prop_assert_eq!(history.undo_label(), Some(EditLabel::DrawGarment));
        prop_assert_eq!(history.loaded(), history.step(), "a load of its own");
        prop_assert_eq!(history.open_gesture(), Some(sketch), "shown, not yet kept");
        if keep {
            history.close_gesture();
            prop_assert!(history.undo(&mut doc).is_some());
            prop_assert_eq!(&doc, &before, "one undo: the document before");
            prop_assert_eq!(state(&history), was);
            prop_assert_eq!(history.redo_label(), Some(EditLabel::DrawGarment));
            prop_assert!(history.redo(&mut doc).is_some());
            prop_assert_eq!(&doc, &garment);
        } else {
            prop_assert_eq!(history.cancel_gesture(&mut doc, sketch), Dirty::ALL);
            prop_assert_eq!(&doc, &before);
            prop_assert_eq!(state(&history), was);
            prop_assert!(!history.can_redo(), "nothing to redo");
        }
        prop_assert!(history.verify(&doc));
        prop_assert!(!history.take_repaired());
    }

    /// "Scarta" after edits on the garment (review M6-a-1 M4): whatever the user did after the
    /// garment, while the document still comes from it (`loaded` is its step) discarding it
    /// brings back the document and the history of before, with nothing to redo; once it
    /// does not (undone, or undone and replaced by an edit) the discard does nothing.
    #[test]
    fn a_garment_is_discarded_after_edits_on_it(
        ops in prop::collection::vec(op(6), 0..80),
        after in prop::collection::vec(op(6), 0..40),
        ease in 1u8..40,
    ) {
        let (mut doc, mut history) = drive(&ops);
        history.close_gesture();
        let before = doc.clone();
        let was = state(&history);
        let mut garment = Document::new_project();
        garment.avatar = before.avatar;
        garment.fit.ease_mm = f32::from(ease);
        prop_assert_eq!(
            history.apply_labeled(
                &mut doc,
                Edit::ReplaceDocument { doc: Box::new(garment) },
                Some(GestureId(77)),
                Some(EditLabel::DrawGarment),
            ),
            Ok(Dirty::ALL)
        );
        let step = history.step();
        drive_on(&mut doc, &mut history, &after);
        if history.loaded() == step {
            prop_assert!(history.discard_step(&mut doc, step).is_some());
            prop_assert_eq!(&doc, &before, "the document before");
            prop_assert_eq!(state(&history), was);
            prop_assert!(!history.can_redo(), "nothing to redo");
            prop_assert_eq!(history.open_gesture(), None);
        } else {
            let (shown, now) = (doc.clone(), state(&history));
            let redo = history.redo_steps();
            prop_assert!(history.discard_step(&mut doc, step).is_none());
            prop_assert_eq!(&doc, &shown);
            prop_assert_eq!(state(&history), now);
            prop_assert_eq!(history.redo_steps(), redo);
        }
        prop_assert!(history.verify(&doc));
        prop_assert!(!history.take_repaired());
    }
}
