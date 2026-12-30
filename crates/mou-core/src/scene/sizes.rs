//! The check of the garment at the nine sizes of the table (D111, D112, M5-T08):
//! [`SizesView`].
//!
//! # Where
//!
//! On a **service engine** ([`Engine::service`]): an engine of its own, with its body, its
//! cut and its table, which the UI never sees. The engine of the UI keeps its body and its
//! table as they are: nothing it shows moves while the sizes are checked. The service engine
//! is made the first time a check is asked and kept for the next ones (its buffers are those
//! of the largest size it met).
//!
//! # When
//!
//! A slice per update of the engine of the UI, at the end of its graph, while a check is
//! asked ([`Command::CheckSizes`](crate::Command::CheckSizes)) and not done. A slice is one of:
//!
//! 1. the BVH of the neutral body, from that of the body of the engine of the UI (the first
//!    check only);
//! 2. the body scene of the service engine around it, with a copy of the workspace of the
//!    ease field of the engine of the UI, if it has one: the first field of the service body
//!    refits its tree instead of building it (the first check only, D122);
//! 3. the service engine around that, the document taken and the first size set (the first
//!    check only; a later one only takes the document);
//! 4. for each size: the body brought to it without its ease;
//! 5. its ease field, alone;
//! 6. the ease, then the curves within [`SIZES_SLICE_MS`]; the cut, alone;
//! 7. then the flattening within [`SIZES_SLICE_MS`], as many slices as it takes; when the
//!    table has settled the size is read (how it prints, its worst seam) and the next size
//!    set.
//!
//! What the flattening does in a slice is cut by its clock, a unit of work at a time
//! ([`PatternInput::paced`](crate::scene::PatternInput::paced)); the steps that are not (the
//! parts of the body, the cut) are each in a slice of its own. The clock only says what goes
//! in which slice: the check is the same to the bit. Without a clock (tests, recipes) the
//! whole check runs in one update.
//!
//! # What the result is of
//!
//! Of the document without the measurements of the sizes: a change of the lines, the pieces,
//! the edges, the mirror, the form, the ease or a measurement that no size sets (stature, arm
//! length, rise) empties it; applying a size or moving one of its five measurements does
//! not. A check asked or running when the document changes starts again from the first size
//! at the first update that does not change it (after a drag, not at every frame of it).
//!
//! # What is kept of each size
//!
//! Besides its state and worst seam, what the print of the size needs ([`SizePrint`], M5-T09):
//! a print of several sizes nested is written from those, once the check is done
//! ([`SizesScene::print_of`]), without computing anything again. Two sizes that print alone may not
//! print together, their pieces not being the same: each says which ([`SizeCheck::apart`]), and the UI
//! offers for one print only sizes that go together.
//!
//! # Memory
//!
//! The view has room for the nine sizes from the start; the service engine allocates when it
//! is made, when it takes a document, and as its buffers grow to the first sizes, like the
//! engine of the UI at a change of size (a new cut makes `faer` analyse the matrices of the
//! pieces). Once a check is done nothing runs and nothing is allocated.

use mou_io::lang::Lang;
use mou_mesh::Bvh;
use mou_mesh::body::{MeasureKey, SIZES_IT, SizeRow};

use crate::Engine;
use crate::doc::{Document, Measurement};
use crate::edit::Dirty;
use crate::pieces::Pieces;
use crate::scene::nest::nests;
use crate::scene::{BodyScene, ClockMs, SizePrint};
use crate::update::{SizeCheck, SizeState, SizesView};

/// What the curves and the flattening take of a slice of the check, ms: a unit of work that
/// would not fit waits for the next slice. The finish of the pieces and the reading of the
/// size come on top, some tenths; the steps that are not cut by the clock (the ease field, the
/// cut) are some 3 ms each. Budget of a slice: 6 ms (`scene/sizes_check_slice`, and
/// `scene/sizes_check_first` for the first check of a session).
pub const SIZES_SLICE_MS: f64 = 2.5;

/// The sizes of the check, in order: those of the table.
fn sizes() -> &'static [SizeRow] {
    &SIZES_IT
}

/// Where the check is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// No check asked, or the check done.
    Idle,
    /// Asked: the document is to be taken (and the service engine made, the first time).
    Start,
    /// The BVH of the neutral body is built: the body scene next.
    Body0,
    /// The body scene of the service engine is made: the engine around it next.
    Engine,
    /// Size `k` is set: its body without the ease next.
    Shape(usize),
    /// The shape of size `k` is there: its ease field, then its ease and the curves.
    Body(usize),
    /// The curves left, then the cut.
    Cut(usize),
    /// The body is cut at size `k`: the flattening, in slices, until it settles.
    Graph(usize),
}

/// What the result is of, beyond the measurements the sizes set: see the
/// [module docs](self).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DocKey {
    base: u32,
    form: u32,
    ease: u32,
    /// The measurements no size sets, as bits; 0 for those it sets.
    others: [u64; Measurement::COUNT],
}

impl DocKey {
    fn of(doc: &Document) -> Self {
        let mut others = [0; Measurement::COUNT];
        for (k, value) in others.iter_mut().enumerate() {
            let key = Measurement::ALL[k];
            if !set_by_sizes(key) {
                *value = doc.avatar.measurements.get(key).to_bits();
            }
        }
        Self {
            base: doc.avatar.base,
            form: doc.avatar.form.to_bits(),
            ease: doc.fit.ease_mm.to_bits(),
            others,
        }
    }
}

/// Writes in the last of `checks` which of those before do not print with it, of those that print at
/// all, and in them that it does not. `prints` are theirs, in the same order.
fn note_apart(checks: &mut [SizeCheck], prints: &[SizePrint]) {
    let _span = tracing::debug_span!("sizes_nest").entered();
    let Some((last, before)) = checks.split_last_mut() else {
        return;
    };
    let Some(own) = prints
        .get(before.len())
        .filter(|_| last.state == SizeState::Ok)
    else {
        return;
    };
    for (check, print) in before.iter_mut().zip(prints) {
        if check.state == SizeState::Ok && !nests((last.size, own), (check.size, print)) {
            check.apart.push(last.size);
            last.apart.push(check.size);
        }
    }
}

/// Whether applying a size sets `key`.
fn set_by_sizes(key: Measurement) -> bool {
    sizes().first().is_some_and(|row| {
        row.entries()
            .iter()
            .any(|&(k, _): &(MeasureKey, f64)| Measurement::from_mesh(k) == key)
    })
}

/// The check of the sizes. See the [module docs](self).
#[expect(
    clippy::struct_excessive_bools,
    reason = "four independent facts of one update, read in one place each"
)]
pub struct SizesScene {
    service: Option<Box<Engine>>,
    /// The BVH of the neutral body and the body scene of the service engine, between the
    /// slices that make it.
    bvh: Option<Bvh>,
    body: Option<BodyScene>,
    phase: Phase,
    /// A check is asked: it runs, or starts again after a change of the document.
    wanted: bool,
    /// The document changed in this update: a check to start waits for the next.
    stirred: bool,
    /// `checkSizes` came in this update.
    asked: bool,
    /// What the check (done, running or to start) is of; `None`: of nothing yet.
    key: Option<DocKey>,
    view: SizesView,
    /// What the print of each size of the table needs, in its order: those of the sizes in
    /// `view.checks` are of the check.
    prints: Vec<SizePrint>,
    changed: bool,
}

impl Default for SizesScene {
    fn default() -> Self {
        Self::new()
    }
}

impl SizesScene {
    /// No check, no service engine; room in the view for every size.
    pub fn new() -> Self {
        Self {
            service: None,
            bvh: None,
            body: None,
            phase: Phase::Idle,
            wanted: false,
            stirred: false,
            asked: false,
            key: None,
            view: SizesView {
                running: false,
                checks: Vec::with_capacity(sizes().len()),
            },
            prints: (0..sizes().len()).map(|_| SizePrint::default()).collect(),
            changed: false,
        }
    }

    /// Asks for the check of the document as it is at the end of the commands of this update
    /// ([`SizesScene::start_asked`] takes it, after [`SizesScene::note_document`]).
    pub fn request(&mut self) {
        self.asked = true;
    }

    /// Starts the check asked in this update, unless one is running or done for the document.
    pub fn start_asked(&mut self) {
        if !std::mem::take(&mut self.asked)
            || self.wanted
            || (self.key.is_some() && self.view.checks.len() == sizes().len())
        {
            return;
        }
        self.wanted = true;
        self.phase = Phase::Start;
        self.set_running(true);
    }

    /// A change of the document (`dirty`, as the graph of the engine of the UI takes it): the
    /// check is emptied if it is not of `doc` any more, and a check asked starts again at the
    /// next quiet update.
    pub fn note_document(&mut self, dirty: Dirty, doc: &Document) {
        self.stirred = false;
        if dirty.is_empty() || (self.key.is_none() && !self.wanted) {
            return;
        }
        let garment = [Dirty::LINES, Dirty::PIECES, Dirty::EDGES, Dirty::SYMMETRY]
            .into_iter()
            .any(|d| dirty.contains(d));
        let changed = garment
            || (dirty.contains(Dirty::AVATAR) && self.key.is_none_or(|key| key != DocKey::of(doc)));
        if !changed {
            return;
        }
        self.stirred = true;
        self.key = None;
        if !self.view.checks.is_empty() {
            self.view.checks.clear();
            self.changed = true;
        }
        if self.wanted {
            self.phase = Phase::Start;
        }
    }

    /// A check is asked and not done: what [`Engine::settle`] waits for.
    pub fn running(&self) -> bool {
        self.wanted
    }

    /// The check is done, and is of the document as the last update left it.
    pub fn done(&self) -> bool {
        self.key.is_some() && !self.wanted && self.view.checks.len() == sizes().len()
    }

    /// What the print of `size` needs, once the check is [done](Self::done); `None` before,
    /// or for a size that is not of the table.
    pub fn print_of(&self, size: u32) -> Option<&SizePrint> {
        if !self.done() {
            return None;
        }
        let k = sizes().iter().position(|row| row.size == size)?;
        self.prints.get(k)
    }

    /// Writes the names of what [`print_of`](Self::print_of) gives, with those of `pieces`.
    pub fn name_prints(&mut self, pieces: &Pieces, lang: Lang) {
        for print in &mut self.prints {
            print.set_names(pieces, lang);
        }
    }

    /// Whether `size` is a size of the table.
    pub fn is_size(size: u32) -> bool {
        sizes().iter().any(|row| row.size == size)
    }

    /// Whether the view changed since the last call.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// The `sizes` section.
    pub fn view(&self) -> &SizesView {
        &self.view
    }

    /// One slice of the check, of `doc`, with the body scene of the engine of the UI (its
    /// asset, and the workspace of its ease field); the whole check without a clock. See the [module docs](self).
    pub fn step(&mut self, body: &BodyScene, doc: &Document, clock: Option<ClockMs>) {
        loop {
            let more = self.slice(body, doc, clock);
            if !more || clock.is_some() {
                return;
            }
        }
    }

    /// One slice; `true` if there is more to do.
    fn slice(&mut self, ui_body: &BodyScene, doc: &Document, clock: Option<ClockMs>) -> bool {
        let asset = ui_body.asset();
        match self.phase {
            Phase::Idle => false,
            // Not in an update that changed the document: a drag would start it at every frame.
            Phase::Start if self.stirred => false,
            Phase::Start => {
                self.key = Some(DocKey::of(doc));
                if self.service.is_none() {
                    let _span = tracing::debug_span!("sizes_bvh").entered();
                    self.bvh = Some(ui_body.neutral_tree());
                    self.phase = Phase::Body0;
                    return true;
                }
                self.take_document(doc);
                true
            }
            Phase::Body0 => {
                let _span = tracing::debug_span!("sizes_body").entered();
                let bvh = self.bvh.take().unwrap_or_else(|| ui_body.neutral_tree());
                let mut body = BodyScene::with_neutral_bvh(asset.clone(), bvh);
                body.share_ease_workspace(ui_body);
                self.body = Some(body);
                self.phase = Phase::Engine;
                true
            }
            Phase::Engine => {
                let _span = tracing::debug_span!("sizes_engine").entered();
                let body = self
                    .body
                    .take()
                    .unwrap_or_else(|| BodyScene::new(asset.clone()));
                self.service = Some(Box::new(Engine::service(body)));
                self.take_document(doc);
                true
            }
            Phase::Shape(k) => {
                if let Some(engine) = self.service.as_deref_mut() {
                    let _span = tracing::debug_span!("sizes_size_shape").entered();
                    engine.service_shape();
                }
                self.phase = Phase::Body(k);
                true
            }
            Phase::Body(k) => {
                if let Some(engine) = self.service.as_deref_mut() {
                    // The tree of the first ease field in a slice of its own (D148), and the
                    // field in another.
                    if engine.service_ease_workspace() || engine.service_ease_field() {
                        return true;
                    }
                    let _span = tracing::debug_span!("sizes_size_body").entered();
                    engine.service_body();
                }
                // The curves in the same slice: the two are under a millisecond.
                self.cut(k, clock)
            }
            Phase::Cut(k) => self.cut(k, clock),
            Phase::Graph(k) => {
                let Some(engine) = self.service.as_deref_mut() else {
                    self.phase = Phase::Start;
                    return true;
                };
                let outcome = {
                    let _span = tracing::debug_span!("sizes_graph").entered();
                    engine.service_graph(clock, SIZES_SLICE_MS)
                };
                let Some(outcome) = outcome else {
                    return true;
                };
                if let Some(print) = self.prints.get_mut(k) {
                    engine.service_print(print);
                }
                let rows = sizes();
                self.view.checks.push(SizeCheck {
                    size: rows[k].size,
                    state: outcome.state,
                    worst_seam_mm: outcome.worst_seam_mm,
                    seam_off: outcome.seam_off,
                    closure_short: outcome.closure_short,
                    apart: Vec::new(),
                });
                note_apart(&mut self.view.checks, &self.prints);
                self.changed = true;
                if let Some(row) = rows.get(k + 1) {
                    engine.service_size(row);
                    self.phase = Phase::Shape(k + 1);
                    true
                } else {
                    self.phase = Phase::Idle;
                    self.wanted = false;
                    self.set_running(false);
                    false
                }
            }
        }
    }

    /// The curves of size `k`, then, in a slice of its own, the cut. Always more to do.
    fn cut(&mut self, k: usize, clock: Option<ClockMs>) -> bool {
        let _span = tracing::debug_span!("sizes_cut").entered();
        let cut = self
            .service
            .as_deref_mut()
            .is_none_or(|engine| engine.service_cut(clock, SIZES_SLICE_MS));
        self.phase = if cut { Phase::Graph(k) } else { Phase::Cut(k) };
        true
    }

    /// The document into the service engine, at the first size; the check empty.
    fn take_document(&mut self, doc: &Document) {
        let Some(engine) = self.service.as_deref_mut() else {
            return;
        };
        engine.service_load(doc);
        if let Some(row) = sizes().first() {
            engine.service_size(row);
        }
        if !self.view.checks.is_empty() {
            self.view.checks.clear();
            self.changed = true;
        }
        self.phase = Phase::Shape(0);
    }

    fn set_running(&mut self, running: bool) {
        if self.view.running != running {
            self.view.running = running;
            self.changed = true;
        }
    }
}
