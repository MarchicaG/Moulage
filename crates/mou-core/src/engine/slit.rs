//! The slits at the hem in the engine (M8, "Tappa spacco"): put on a seam, dragged by the end
//! where the sewing starts, taken away. The gesture is that of the slider of a zip
//! ([`engine::zip`](super::zip)), on the table: the end follows the pointer along the seam in
//! steps of 10 mm, two taps on it take the slit away. It is on one line alone, never as long as
//! its seam, and no farther than [`SeamClosure::seam_mm`](crate::scene::SeamClosure::seam_mm).

use glam::DVec2;

use super::Engine;
use super::zip::{ChipKey, DOUBLE_TAP_MS, SLIDER_HOLD_MM};
use crate::closures::{CLOSURE_STEP_MM, Slit};
use crate::command::{Command, Mode};
use crate::edit::{Edit, EditLabel, GestureId};
use crate::event::RejectReason;
use crate::lines::CurveId;
use crate::pieces::{EdgeKey, PieceId};
use crate::scene::closures::track::{FirstZip, Track, TrackEdge};
use crate::scene::pattern::Cutting;
use crate::update::{ClosureChip, ClosureProblem, PatternEdgeKind, PocketProblem, SelectionView};

/// The length of a slit put on a seam, mm, if the seam has room for it.
pub const FIRST_SLIT_MM: f64 = 200.0;

/// The end of a slit being dragged.
#[derive(Default)]
pub(super) struct SlitDrag {
    /// Only its edges: the pieces along the slit.
    track: Track,
    /// The line, and the slit it had at the `down`.
    taken: Option<(CurveId, Slit)>,
    /// How far it can go, mm.
    most_mm: f64,
    /// Where the end was at the `down`, and the pointer, mm from the hem.
    from_mm: f64,
    grab_mm: f64,
    moved: bool,
    held: Option<ClosureProblem>,
    /// The last tap on an end: its line, and when.
    last_tap: Option<(CurveId, f64)>,
}

impl Engine {
    /// The `down` on the end of the slit of `edge`, on the table at `at`. `false` if the table
    /// has no such slit.
    pub(super) fn slit_down(&mut self, edge: EdgeKey, at: DVec2) -> bool {
        let drag = &mut self.slit;
        drag.track.clear();
        (drag.taken, drag.moved, drag.held) = (None, false, None);
        let set = self.scene.pattern.slits();
        let own = (0..)
            .zip(&set.closures)
            .find(|(_, c)| c.curve == edge.curve);
        let Some((index, own)) = own.filter(|(_, c)| c.problem.is_none()) else {
            return false;
        };
        let along = set.edges.iter().filter(|e| e.closure == index);
        drag.track.edges.extend(along.map(|e| TrackEdge {
            line: 0,
            piece: e.piece,
            edge: e.edge,
            chain_mm: e.chain_mm,
        }));
        (drag.most_mm, drag.from_mm) = (own.seam_mm, own.span[1]);
        // The document may have changed since the table was made, in the same frame.
        let slit = self.doc.edges.closures().slit(edge.curve);
        let x = self
            .scene
            .pattern
            .along_track(&self.slit.track, edge.piece, at);
        let (Some(slit), Some(x)) = (slit, x) else {
            return false;
        };
        self.slit.taken = Some((edge.curve, slit));
        self.slit.grab_mm = x;
        self.interaction.selection = Some(SelectionView::Edge {
            piece: edge.piece,
            curve: edge.curve,
        });
        true
    }

    /// The end follows the pointer to `at` of the table, on `piece`.
    pub(super) fn slit_move(&mut self, gesture: GestureId, piece: PieceId, at: DVec2) {
        let along = self.scene.pattern.along_track(&self.slit.track, piece, at);
        let drag = &mut self.slit;
        let (Some(x), Some((curve, before))) = (along, drag.taken) else {
            return;
        };
        let travel = x - drag.grab_mm;
        let near = travel.abs() <= SLIDER_HOLD_MM;
        if near && !drag.moved {
            return;
        }
        (drag.moved, drag.last_tap) = (true, None);
        let want = drag.from_mm + travel;
        let steps = |mm: f64| mm / CLOSURE_STEP_MM;
        let most = (steps(drag.most_mm) + 1e-9).floor();
        drag.held = (steps(want).round() > most).then_some(ClosureProblem::NoRoom);
        let slit = if near {
            before
        } else {
            Slit {
                from: before.from,
                mm: steps(want).round().min(most).max(1.0) * CLOSURE_STEP_MM,
            }
        };
        self.write_slit(curve, Some(slit), gesture);
    }

    /// The `up` of the end: a tap that follows another soon enough takes the slit away.
    pub(super) fn slit_up(&mut self, gesture: GestureId) {
        self.slit.held = None;
        let Some((curve, _)) = self.slit.taken.filter(|_| !self.slit.moved) else {
            return;
        };
        let now = self.clock.map_or(0.0, |now| now());
        let last = self.slit.last_tap.take();
        if last.is_some_and(|(of, at)| of == curve && now - at <= DOUBLE_TAP_MS) {
            self.write_slit(curve, None, gesture);
        } else {
            self.slit.last_tap = Some((curve, now));
        }
    }

    /// The gesture ended without its `up`, or another began: the next tap is a first tap.
    pub(super) fn drop_slit(&mut self) {
        self.slit.held = None;
        self.slit.last_tap = None;
    }

    /// `setZip`, `setFly`, `setSlit`, `setFlounce`, `setCollar`, `setBias`, `setCuff` and `setElastic`.
    pub(super) fn set_opening(&mut self, cmd: &Command) {
        match *cmd {
            Command::SetZip { curve, on, gesture } => self.set_zip(curve, on, gesture),
            Command::SetFly { curve, on, gesture } => self.set_fly(curve, on, gesture),
            Command::SetSlit { curve, on, gesture } => self.set_slit(curve, on, gesture),
            Command::SetFlounce {
                curve,
                flounce,
                gesture,
            } => self.set_flounce(curve, flounce, gesture),
            Command::SetCollar { curve, on, gesture } => self.set_collar(curve, on, gesture),
            Command::SetBias { curve, gesture } => self.set_bias(curve, gesture),
            Command::SetFrontZip { curve, gesture } => self.set_front_zip(curve, gesture),
            Command::SetCuff { curve, mm, gesture } => self.set_cuff(curve, mm, gesture),
            Command::SetElastic { curve, mm, gesture } => self.set_elastic(curve, mm, gesture),
            _ => {}
        }
    }

    /// [`Command::SetSlit`].
    #[inline(never)]
    pub(super) fn set_slit(&mut self, curve: CurveId, on: bool, gesture: GestureId) {
        let has = self.doc.edges.closures().slit(curve).is_some();
        if on == has {
            return;
        }
        if on {
            let Some(first) = self.first_slit(curve) else {
                self.reject(RejectReason::UnknownId, format!("no seam on {}", curve.0));
                return;
            };
            if let Some(slit) = slit_of(&first) {
                self.write_slit(curve, Some(slit), gesture);
            }
        } else {
            self.write_slit(curve, None, gesture);
        }
        self.end_gesture(gesture);
    }

    pub(super) fn first_slit(&mut self, curve: CurveId) -> Option<FirstZip> {
        let mirror = self.mirror_on();
        let copies = if mirror {
            &self.copies
        } else {
            &self.doc.mirrored
        };
        let cutting = Cutting { copies, mirror };
        let body = &self.scene.body;
        self.scene
            .pattern
            .first_slit(curve, FIRST_SLIT_MM, body, cutting)
    }

    fn write_slit(&mut self, curve: CurveId, slit: Option<Slit>, gesture: GestureId) {
        let edit = Edit::SetSlit { curve, slit };
        match self.history.apply(&mut self.doc, edit, Some(gesture)) {
            Ok(dirty) => self.changed(dirty),
            Err(err) => self.reject(err.into(), format!("{err}: {:?}", EditLabel::SetSlit)),
        }
    }

    /// The chip "Spacco" of the seam selected, after the table is brought up to date.
    pub(super) fn refresh_slit_chip(&mut self) {
        let key = self.chip_key(self.slit.held);
        if self.slit_chip_for == Some(key) {
            return;
        }
        self.slit_chip_for = Some(key);
        self.interaction.slit = self.slit_chip();
    }

    fn slit_chip(&mut self) -> Option<ClosureChip> {
        let curve = self.chip_curve()?;
        let set = self.scene.pattern.slits();
        let own = set.closures.iter().find(|c| c.curve == curve);
        if let (Some(own), Some(_)) = (own, self.doc.edges.closures().slit(curve)) {
            let short = own.note == Some(crate::ClosureNote::Short);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a float cast saturates: a file can ask for anything"
            )]
            let cm = |mm: f64| (mm / CLOSURE_STEP_MM).round() as u32;
            let holds = own.problem.is_none();
            return Some(ClosureChip {
                curve,
                on: true,
                label_cm: if holds { own.label_cm() } else { 0 },
                whole: false,
                asked_cm: own.asked.mm.filter(|_| short).map(cm),
                place: own.place,
                problem: own.problem,
                note: own.note,
                held: self.slit.held,
                fly: None,
                opens: None,
            });
        }
        let first = self.first_slit(curve)?;
        Some(ClosureChip {
            curve,
            on: false,
            label_cm: first.label_cm,
            whole: false,
            asked_cm: None,
            place: first.place,
            problem: first.problem,
            note: None,
            held: None,
            fly: None,
            opens: None,
        })
    }

    /// The line or centre selected, if the chips of the seams are for it.
    pub(super) fn chip_curve(&self) -> Option<CurveId> {
        if !matches!(self.interaction.mode, Mode::Lines | Mode::Pattern) {
            return None;
        }
        let (curve, piece) = match self.interaction.selection? {
            SelectionView::Curve { id, .. } => (id, None),
            SelectionView::Centre { curve } => (curve, None),
            SelectionView::Edge { piece, curve } => (curve, Some(piece)),
            SelectionView::Node { .. } | SelectionView::Piece { .. } => return None,
        };
        let sewn = piece.is_none_or(|piece| {
            use PatternEdgeKind::{CentreSeam, Seam};
            let view = self.scene.pattern.view();
            let edges = view.pieces.iter().filter(|p| p.id == piece);
            edges
                .flat_map(|p| &p.edges)
                .any(|e| e.curve == curve && matches!(e.kind, Seam | CentreSeam))
        });
        // What the line has and is sewn into nothing is taken away from here too.
        (sewn || self.unsewn_on(curve)).then_some(curve)
    }

    fn unsewn_on(&self, curve: CurveId) -> bool {
        let pattern = &self.scene.pattern;
        let openings = [pattern.closures(), pattern.slits()];
        let mut openings = openings.into_iter().flat_map(|set| &set.closures);
        let why = Some(ClosureProblem::Unsewn);
        let mut pockets = pattern.pockets().0.pockets.iter();
        openings.any(|c| c.curve == curve && c.problem == why)
            || pockets.any(|p| p.curve == curve && p.problem == Some(PocketProblem::Unsewn))
    }

    pub(super) fn chip_key(&self, held: Option<ClosureProblem>) -> ChipKey {
        ChipKey {
            selection: self.interaction.selection,
            table: self.pattern_changes,
            settings: self.settings_revision,
            held,
            mode: self.interaction.mode,
        }
    }
}

/// The slit a tap writes; `None` if it does not hold.
pub(super) fn slit_of(first: &FirstZip) -> Option<Slit> {
    let mm = first.closure.mm.filter(|_| first.problem.is_none())?;
    let from = first.closure.from;
    Some(Slit { from, mm })
}
