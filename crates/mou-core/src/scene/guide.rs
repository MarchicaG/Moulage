//! The facts of the first-garment guide (D105, M5-T01): [`GuideView`].
//!
//! The guide of the UI is a recipe of steps; a step is done when these facts say so. They are
//! derived from the document and the scene like every other view, never saved, and are those
//! of a new engine on the same document in the same mode:
//!
//! - **Traced references**: a reference is traced when "Ricalca" would refuse it as
//!   `overlapsLine` (`tool::edit_ops::plan_trace`): a line of the document runs along its
//!   stretch, whoever drew it. The stretch of each reference (the whole path, or its left
//!   run with the mirror on) depends only on the body asset and the mirror, so it is found
//!   once per state of the mirror and kept; the test along the lines runs again only when a
//!   path, the body or the mirror changed, on the points of the reference on the body now,
//!   and not before the end of a gesture ([`Paths::Held`]): a dragged node or slider pays
//!   for it once, at its end.
//! - **Closed zones, pieces, hem, centres, printable**: counted again only when one of their
//!   inputs moved: the revision of the piece scene, the settings of the pieces and edges of
//!   the document, the table, the mode, the mirror, the stale curves. A frame at rest does
//!   nothing, and the span `guide` is there only when there is work.
//! - **Printable**: [`PatternScene::ready_to_print`], the condition of the print bar; and
//!   when it is not, why ([`PatternScene::print_missing`], `notShown` when the table is not
//!   looked at), counted with the other facts (M5-T10). With it, the note `snug` of the piece
//!   that pulls most ([`PatternScene::tightest_snug`]): the guide's verdict is the table's.
//!
//! Memory: once the first update has grown the buffers (the stretches of the current state of
//! the mirror, the points of the longest reference), an update allocates nothing; switching
//! the mirror for the first time finds the stretches of the other state.

use glam::Vec3A;

use crate::event::RejectReason;
use crate::lines::CurveId;
use crate::pieces::{CentreKind, EdgeKey, Edges, PieceId, Pieces};
use crate::refs::RefLineKey;
use crate::scene::pieces::{CENTRE_BACK_BIT, CENTRE_FRONT_BIT};
use crate::scene::{BodyScene, CurveScene, MirrorScene, PatternScene, PieceScene};
use crate::tool::edit_ops::{LineBox, along_a_line, line_boxes, stretch_points, trace_stretch};
use crate::update::{GuideView, PieceStatus, PrintMissing, PrintMissingWhy};

/// The paths of the curves, for the test of the references along them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paths {
    /// As when last tested (the body and the mirror are compared too).
    Same,
    /// Some path may have moved (an edit of the lines, a curve evaluated again).
    Changed,
    /// A gesture is open (a node or a slider dragged): the test waits for its end, whatever
    /// moved, so a drag frame does not pay for it; `changed` as [`Paths::Changed`], kept for
    /// the end.
    Held { changed: bool },
}

/// What the guide reads, as of this update.
pub struct GuideInput<'a> {
    pub body: &'a BodyScene,
    /// The mirror while it is on.
    pub mirror: Option<&'a MirrorScene>,
    pub curves: &'a CurveScene,
    /// Whether the paths of the curves may have moved since the references were tested.
    pub paths: Paths,
    /// Curves still stale: the cut waits for them.
    pub curves_pending: u32,
    pub pieces: &'a PieceScene,
    pub doc_pieces: &'a Pieces,
    pub doc_edges: &'a Edges,
    /// Grows whenever the pieces of the document or the settings of their edges change
    /// (the engine's settings revision).
    pub settings_revision: u32,
    /// The cut is made: a piece in the document, or the pieces mode.
    pub regions_needed: bool,
    pub pattern: &'a PatternScene,
    /// Grows whenever the table changed (the `pattern` section).
    pub pattern_revision: u32,
    /// The table is looked at: the pattern mode, or the garment worn outside the lines mode.
    pub table_looked_at: bool,
}

/// The centre edges of piece `id` that are not on the fold (a seam or open), of those its
/// region borders (`bits`, [`PieceScene::centres`]): the rule of the copies with the mirror
/// on (D49), [`Edges::centre_kind`].
fn unfolded_centres(bits: u8, id: PieceId, edges: &Edges) -> u32 {
    let both = bits == CENTRE_FRONT_BIT | CENTRE_BACK_BIT;
    [
        (CENTRE_FRONT_BIT, CurveId::CENTRE_FRONT),
        (CENTRE_BACK_BIT, CurveId::CENTRE_BACK),
    ]
    .into_iter()
    .filter(|&(bit, curve)| {
        bits & bit != 0 && edges.centre_kind(EdgeKey { piece: id, curve }, both) != CentreKind::Fold
    })
    .map(|_| 1)
    .sum()
}

/// What "Ricalca" does with one reference in one state of the mirror.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stretch {
    /// The middle line itself (centre front or back with the mirror on): always refused.
    Middle,
    /// Never refused as `overlapsLine`: no such reference, or nothing of it on the left.
    Never,
    /// The points `from..to` of the run list, of the reference `key`.
    Run {
        key: RefLineKey,
        from: u32,
        to: u32,
        closed: bool,
    },
}

/// The stretches of every reference in one state of the mirror.
struct Stretches {
    run: Vec<usize>,
    keys: [Stretch; RefLineKey::COUNT],
}

impl Stretches {
    /// Allocates: once per state of the mirror.
    #[cold]
    fn find(body: &BodyScene, mirror: Option<&MirrorScene>) -> Self {
        let mut run = Vec::new();
        let keys = RefLineKey::ALL.map(|key| match trace_stretch(body, mirror, key) {
            Ok(stretch) => {
                let from = u32::try_from(run.len()).unwrap_or(u32::MAX);
                run.extend_from_slice(&stretch.run);
                let to = u32::try_from(run.len()).unwrap_or(u32::MAX);
                Stretch::Run {
                    key: stretch.key,
                    from,
                    to,
                    closed: stretch.closed,
                }
            }
            Err(RejectReason::OverlapsLine) => Stretch::Middle,
            Err(_) => Stretch::Never,
        });
        Self { run, keys }
    }
}

/// What the counted facts (zones, pieces, hem, centres, printable) depend on: when none of it
/// moved, nothing is counted again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FactsKey {
    pieces: u64,
    settings: u32,
    pattern: u32,
    /// `regions_needed`, `table_looked_at`, the mirror on and stale curves, one bit each.
    flags: u8,
}

/// The facts of the guide. See the [module docs](self).
pub struct GuideScene {
    /// The stretches with the mirror off (0) and on (1), once found.
    stretches: [Option<Stretches>; 2],
    /// The points of the reference being tested.
    points: Vec<Vec3A>,
    /// The boxes of the lines, for the test.
    boxes: Vec<LineBox>,
    /// Body revision and mirror the traced references are of; `None` to test again.
    traced_for: Option<(u32, bool)>,
    /// Some path moved during a gesture: the references are tested at its end.
    paths_behind: bool,
    traced: [bool; RefLineKey::COUNT],
    /// Tests along the lines since the scene was made: what the tests count.
    tests: u64,
    /// What the counted facts are of; `None` to count again.
    facts_for: Option<FactsKey>,
    /// Counts of the facts since the scene was made: what the tests count.
    counts: u64,
    view: GuideView,
    changed: bool,
}

impl Default for GuideScene {
    fn default() -> Self {
        Self::new()
    }
}

impl GuideScene {
    /// Nothing traced, no zone, no piece. The list of the traced references has room for all
    /// of them.
    pub fn new() -> Self {
        Self {
            stretches: [None, None],
            points: Vec::new(),
            boxes: Vec::new(),
            traced_for: None,
            paths_behind: false,
            traced: [false; RefLineKey::COUNT],
            tests: 0,
            facts_for: None,
            counts: 0,
            view: GuideView {
                traced: Vec::with_capacity(RefLineKey::COUNT),
                ..GuideView::default()
            },
            changed: false,
        }
    }

    /// Brings the facts up to date. See the [module docs](self).
    pub fn update(&mut self, input: &GuideInput<'_>) {
        let mirror_on = input.mirror.is_some();
        let traced_for = Some((input.body.revision(), mirror_on));
        let facts_for = Some(FactsKey {
            pieces: input.pieces.revision(),
            settings: input.settings_revision,
            pattern: input.pattern_revision,
            flags: u8::from(input.regions_needed)
                | u8::from(input.table_looked_at) << 1
                | u8::from(mirror_on) << 2
                | u8::from(input.curves_pending > 0) << 3,
        });
        let retest = match input.paths {
            Paths::Held { changed } => {
                self.paths_behind |= changed;
                false
            }
            Paths::Changed => true,
            Paths::Same => self.paths_behind || self.traced_for != traced_for,
        };
        let recount = self.facts_for != facts_for;
        if !retest && !recount {
            return;
        }
        let _span = tracing::debug_span!("guide").entered();
        if retest {
            self.paths_behind = false;
            self.traced_for = traced_for;
            self.test_traced(input);
        }
        self.facts_for = facts_for;
        self.counts += 1;
        let closed_zones = if !input.regions_needed {
            0
        } else if input.curves_pending > 0 {
            self.view.closed_zones
        } else {
            input.pieces.closed_regions()
        };
        let pieces = input
            .doc_pieces
            .ids()
            .iter()
            .filter(|&&id| input.pieces.status(id).0 == PieceStatus::Ok)
            .count();
        let pieces = u32::try_from(pieces).unwrap_or(u32::MAX);
        let missing = if input.table_looked_at {
            input.pattern.print_missing(input.pieces, input.doc_pieces)
        } else {
            Some(PrintMissing {
                why: PrintMissingWhy::NotShown {},
                piece: None,
                curve: None,
            })
        };
        let printable = missing.is_none();
        let snug = input.pattern.tightest_snug().filter(|_| printable);
        let ok = |id: PieceId| input.pieces.status(id).0 == PieceStatus::Ok;
        let hem_dropped = input
            .pieces
            .hems()
            .iter()
            .any(|h| ok(h.piece) && input.doc_edges.drop(h.curve) > 0.0);
        let centre_seams = if mirror_on {
            input
                .doc_pieces
                .ids()
                .iter()
                .filter(|&&id| ok(id))
                .map(|&id| unfolded_centres(input.pieces.centres(id), id, input.doc_edges))
                .sum()
        } else {
            0
        };

        let same_traced = self.sync_traced();
        let view = &mut self.view;
        if !same_traced
            || view.closed_zones != closed_zones
            || view.pieces != pieces
            || view.printable != printable
            || view.missing != missing
            || view.hem_dropped != hem_dropped
            || view.centre_seams != centre_seams
            || view.snug != snug
        {
            view.closed_zones = closed_zones;
            view.pieces = pieces;
            view.printable = printable;
            view.missing = missing;
            view.hem_dropped = hem_dropped;
            view.centre_seams = centre_seams;
            view.snug = snug;
            self.changed = true;
        }
    }

    /// Brings the list of the traced references of the view in line with the tests; `true` when
    /// it was already.
    fn sync_traced(&mut self) -> bool {
        let view = &mut self.view;
        let same = view.traced.len() == self.traced.iter().filter(|&&t| t).count()
            && view.traced.iter().all(|k| self.traced[k.index()]);
        if !same {
            view.traced.clear();
            view.traced.extend(
                RefLineKey::ALL
                    .into_iter()
                    .filter(|k| self.traced[k.index()]),
            );
        }
        same
    }

    /// Whether the view changed since the last call.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// The `guide` section.
    pub fn view(&self) -> &GuideView {
        &self.view
    }

    /// Tests of the references along the lines since the scene was made: what the tests
    /// count to check that an update without changes does none.
    pub fn tests(&self) -> u64 {
        self.tests
    }

    /// Updates that did any work (tested the references or counted the facts) since the
    /// scene was made: what the tests count to check that a frame at rest does none.
    pub fn counts(&self) -> u64 {
        self.counts
    }

    /// Which references a line runs along, on the body and the curves of `input`.
    fn test_traced(&mut self, input: &GuideInput<'_>) {
        self.tests += 1;
        let slot = usize::from(input.mirror.is_some());
        line_boxes(input.curves, input.mirror, &mut self.boxes);
        let stretches =
            self.stretches[slot].get_or_insert_with(|| Stretches::find(input.body, input.mirror));
        // A reference of the right half with the mirror on is its twin on the left: tested once.
        let mut known: [Option<bool>; RefLineKey::COUNT] = [None; RefLineKey::COUNT];
        for key in RefLineKey::ALL {
            self.traced[key.index()] = match stretches.keys[key.index()] {
                Stretch::Middle => true,
                Stretch::Never => false,
                Stretch::Run {
                    key: traced,
                    from,
                    to,
                    closed,
                } => *known[traced.index()].get_or_insert_with(|| {
                    let run = &stretches.run[from as usize..to as usize];
                    let positions = input.body.ref_line(traced).points;
                    stretch_points(positions, run, closed, &mut self.points);
                    along_a_line(&self.points, input.curves, input.mirror, &self.boxes)
                }),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Engine, Mode};

    /// The boxes only skip lines too far to count: with boxes that skip nothing every
    /// reference gives the same answer, the mirror off and on.
    #[test]
    fn the_boxes_change_no_answer() {
        let mut engine = Engine::new();
        engine.submit(Command::SetMode { mode: Mode::Lines });
        for line in [RefLineKey::Waist, RefLineKey::SideL, RefLineKey::ArmholeR] {
            engine.submit(Command::TraceReference { line });
        }
        engine.settle();
        let scene = engine.scene();
        let mut points = Vec::new();
        let mut boxes = Vec::new();
        let mut seen = 0;
        for mirror in [None, Some(&scene.mirror)] {
            line_boxes(&scene.curves, mirror, &mut boxes);
            let all = vec![[Vec3A::NEG_INFINITY, Vec3A::INFINITY]; boxes.len()];
            for key in RefLineKey::ALL {
                let Ok(stretch) = trace_stretch(&scene.body, mirror, key) else {
                    continue;
                };
                let positions = scene.body.ref_line(stretch.key).points;
                stretch_points(positions, &stretch.run, stretch.closed, &mut points);
                let culled = along_a_line(&points, &scene.curves, mirror, &boxes);
                assert_eq!(
                    culled,
                    along_a_line(&points, &scene.curves, mirror, &all),
                    "{key:?}"
                );
                seen += usize::from(culled);
            }
        }
        assert!(seen >= 4, "{seen}");
    }
}
