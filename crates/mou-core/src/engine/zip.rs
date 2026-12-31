//! The zips in the engine (M8-T10, M8-T13): put on a seam, dragged by the slider, taken away;
//! on the body and on the table the same gesture.
//!
//! - **What is dragged** is the slider, the end of the zip that is not where it starts
//!   ([`ZipLine::slider`], `ClosureMarkView::slider`). The pointer gives a position on the way
//!   the zip can go ([`Track`]), on the body the nearest point of the seam on screen, on the
//!   table the nearest of the edges of the piece it was grabbed on; the slider keeps the
//!   distance from it that it had at the `down`.
//! - **What is written.** The line the slider is in gets a length in steps of 10 mm; the lines
//!   before it are open whole; those after it get back what they had, or nothing if they were
//!   of this zip. So a slider dragged over the waist writes two closures, in the one step of
//!   its gesture, and a drag back leaves none. Dragged to the end of a line the zip is as long
//!   as the line at every size (`mm: null`).
//! - Within [`SLIDER_HOLD_MM`] of the `down` the document has what it had, to the bit: a length
//!   read from a file that is no step survives a tap.
//! - **Two taps** on a slider within [`DOUBLE_TAP_MS`] take the zip away, all its lines.
//! - A **fly** is dragged as a zip, between its bounds and in its own line alone.
//! - The 20 mm from the crotch and from the other seams are the scene's
//!   ([`closures`](crate::scene::closures)), at every size; here a length is only kept from
//!   asking for more than there is.
//!
//! [`ZipLine::slider`]: crate::scene::pattern::ZipLine

use glam::{DVec2, Vec2};

use super::Engine;
use super::collar::trial_input;
use crate::closures::{
    CLOSURE_STEP_MM, Closure, ClosureKind, FLY_OPEN_MAX_MM, FLY_OPEN_MIN_MM, FLY_OPEN_MM,
};
use crate::command::{Mode, PointerDevice};
use crate::edit::{Dirty, Edit, EditLabel, GestureId};
use crate::event::RejectReason;
use crate::lines::CurveId;
use crate::pieces::{CentreKind, EdgeKey, PieceId};
use crate::refs::RefLineKey;
use crate::scene::closures::track::{RemedyZip, Track};
use crate::scene::entry::MAX_PARTS;
use crate::scene::pattern::{Cutting, TapZip};
use crate::scene::pieces::{CENTRE_BACK_BIT, CENTRE_FRONT_BIT};
use crate::tool::hit::Picker;
use crate::tool::radii;
use crate::tool::snap::centre_snap;
use crate::update::{ClosureChip, ClosureProblem, SelectionView, SnapKey};

/// The length of a zip put on a seam, mm, if the seam has it and nothing says how long it must
/// be to let the wearer in: see [`Engine::first_zip_mm`].
pub const FIRST_ZIP_MM: f64 = 200.0;
/// Within this much travel from the `down`, mm, the closures stay as they were.
pub const SLIDER_HOLD_MM: f64 = 4.0;
/// Two taps on a slider this close in time, ms, take the zip away.
pub const DOUBLE_TAP_MS: f64 = 450.0;

/// The slider being dragged, and the buffers of the gesture.
#[derive(Default)]
pub(super) struct ZipDrag {
    track: Track,
    /// Per line of the track, the closure it had at the `down`.
    before: Vec<Option<Closure>>,
    /// How many lines of the track the zip was in at the `down`.
    lines: usize,
    /// Where the opening starts on the first line, mm: past a seam it starts from.
    open_mm: f64,
    /// Where the slider was at the `down`, and the pointer, mm along the track.
    from_mm: f64,
    grab_mm: f64,
    /// The slider follows the pointer: no longer a tap.
    moved: bool,
    held: Option<ClosureProblem>,
    /// The last tap on a slider: the line its zip starts on, and when.
    last_tap: Option<(CurveId, f64)>,
}

/// What [`Engine::refresh_zip_chip`] was last made for.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct ChipKey {
    pub selection: Option<SelectionView>,
    pub table: u32,
    pub settings: u32,
    pub held: Option<ClosureProblem>,
    pub mode: Mode,
}

impl Engine {
    /// The length of the zip a tap puts on `curve`, before it is held to the seam, where the
    /// remedy says nothing of it ([`Engine::remedy_zip`]): on the centre the program leaves
    /// open by itself (D116), that opening, which the zip takes the place of; otherwise
    /// [`FIRST_ZIP_MM`], or [`FLY_OPEN_MM`] with a `fly`.
    fn first_zip_mm(&self, curve: CurveId, fly: bool) -> f64 {
        let found = self.scene.pattern.openings().first();
        let own = found.filter(|o| self.found_centre() == Some(curve) && o.total_mm.is_finite());
        let first = if fly { FLY_OPEN_MM } else { FIRST_ZIP_MM };
        own.map_or(first, |o| {
            (o.total_mm / CLOSURE_STEP_MM - 1e-6).ceil().max(1.0) * CLOSURE_STEP_MM
        })
    }

    /// The centre the program leaves open by itself (D116).
    pub(super) fn found_centre(&self) -> Option<CurveId> {
        let found = self.scene.pattern.openings().first()?;
        Some(if found.back {
            CurveId::CENTRE_BACK
        } else {
            CurveId::CENTRE_FRONT
        })
    }

    /// Whether the check "can it be put on?" proposes a zip on `curve`
    /// ([`Entry::remedy`](crate::scene::entry::Entry::remedy)).
    fn is_remedy(&self, curve: CurveId) -> bool {
        let entry = self.scene.pattern.entry();
        let zips = entry.into_iter().flat_map(|e| [e.remedy, e.also]);
        let mut parts = zips.flatten().flat_map(|r| r.parts).flatten();
        parts.any(|p| p.curve == curve)
    }

    /// The zips that let the wearer in, if the check proposes them and one is on `curve`
    /// ([`Engine::is_remedy`]): one, or two; `None` too if its lines do not take them.
    pub(super) fn remedy_zip(&mut self, curve: CurveId) -> Option<RemedyZip> {
        if !self.is_remedy(curve) {
            return None;
        }
        let entry = self.scene.pattern.entry()?;
        let parts = [entry.remedy, entry.also].map(|r| r.map_or([None; MAX_PARTS], |r| r.parts));
        let mirror = self.mirror_on();
        let copies = if mirror {
            &self.copies
        } else {
            &self.doc.mirrored
        };
        let cutting = Cutting { copies, mirror };
        let doc = self.doc.edges.closures();
        self.scene.pattern.remedy_zip(curve, parts, doc, cutting)
    }

    /// Whether the table is kept up to date in the lines mode, for the zips, the waistbands,
    /// the facings, the collars and the cuffs:
    /// the document has some, or a line along a piece, or a centre, is selected and could take
    /// one. Not
    /// while a new zip is no matter and the pointer draws.
    pub(super) fn zips_wanted(&self) -> bool {
        if self.interaction.mode != Mode::Lines || self.doc.pieces.is_empty() {
            return false;
        }
        !self.doc.edges.closures().is_empty()
            || !self.doc.edges.bands().is_empty()
            || self.history.open_gesture().is_none()
                && match self.interaction.selection {
                    Some(SelectionView::Curve { id, .. }) => self.scene.pieces.borders(id),
                    Some(SelectionView::Centre { .. }) => true,
                    _ => false,
                }
    }

    /// The slider under `at` (CSS px), if it is the nearest thing there: a node nearer than it
    /// wins. The zips are drawn on the half they are on, also with the mirror on.
    pub(super) fn slider_at(&self, at: Vec2, device: PointerDevice) -> Option<CurveId> {
        let zips = self.scene.pattern.zip_lines();
        if zips.lines.is_empty() {
            return None;
        }
        let viewport = self.view.viewport().size_css();
        let picker = Picker::new(&self.scene.body, self.view.camera(), at, viewport);
        let mut best: Option<(CurveId, f32)> = None;
        for zip in &zips.lines {
            let Some(slider) = zip.slider else { continue };
            let Some(px) = picker.project(slider).map(|p| p.distance(at)) else {
                continue;
            };
            let near = px <= radii(device).slider_px && best.is_none_or(|(_, b)| px < b);
            if near && picker.visible(slider, 0) {
                best = Some((zip.curve, px));
            }
        }
        let (curve, px) = best?;
        let node = picker.nearest_node(&self.doc.lines, px, None);
        node.is_none_or(|n| n.dist_px >= px).then_some(curve)
    }

    /// The centre under a tap at `at` that joins the two halves of a piece.
    pub(super) fn sewn_centre_at(&self, at: Vec2, device: PointerDevice) -> Option<CurveId> {
        if !self.mirror_on() {
            return None;
        }
        let viewport = self.view.viewport().size_css();
        let picker = Picker::new(&self.scene.body, self.view.camera(), at, viewport);
        let radius = radii(device).curve_px;
        let snap = centre_snap(&[picker], &self.scene, &self.scene.mirror, radius)?;
        let (curve, bit) = match snap.key? {
            SnapKey::RefLine {
                key: RefLineKey::CenterFront,
            } => (CurveId::CENTRE_FRONT, CENTRE_FRONT_BIT),
            SnapKey::RefLine {
                key: RefLineKey::CenterBack,
            } => (CurveId::CENTRE_BACK, CENTRE_BACK_BIT),
            _ => return None,
        };
        let sewn = |&piece: &PieceId| {
            let bits = self.scene.pieces.centres(piece);
            let both = bits == CENTRE_FRONT_BIT | CENTRE_BACK_BIT;
            let kind = self.doc.edges.centre_kind(EdgeKey { piece, curve }, both);
            bits & bit != 0 && kind == CentreKind::Seam
        };
        self.doc.pieces.ids().iter().any(sewn).then_some(curve)
    }

    /// Takes hold of the slider of the zip of `curve`: the way it can go and what the lines of
    /// it have. `false` if the table has no such zip.
    fn take_slider(&mut self, curve: CurveId) -> bool {
        let mut zip = std::mem::take(&mut self.zip);
        let taken = self.fill_drag(curve, &mut zip);
        self.zip = zip;
        taken
    }

    fn fill_drag(&mut self, curve: CurveId, zip: &mut ZipDrag) -> bool {
        (zip.moved, zip.held, zip.lines) = (false, None, 0);
        let find = |e: &Self, curve: CurveId| {
            let set = &e.scene.pattern.closures().closures;
            set.iter().position(|c| c.curve == curve)
        };
        let Some(own) = find(self, curve) else {
            return false;
        };
        let group = self.scene.pattern.closures().closures[own].group;
        // The zip starts on the line of the group from which the way runs through all of it;
        // two zips that meet end to end have no such line, and each is dragged alone.
        let count = self.scene.pattern.closures().closures.len();
        for i in (0..count).chain([own]) {
            let set = &self.scene.pattern.closures().closures;
            let first = set[i];
            if first.problem.is_some() || first.group != group {
                continue;
            }
            let of_group = set.iter().filter(|c| c.group == group).count();
            let mirror = self.mirror_on();
            let copies = if mirror {
                &self.copies
            } else {
                &self.doc.mirrored
            };
            let cutting = Cutting { copies, mirror };
            let pattern = &mut self.scene.pattern;
            if !pattern.zip_track(first.curve, first.asked.from, cutting, &mut zip.track) {
                continue;
            }
            let set = &self.scene.pattern.closures().closures;
            let along = zip.track.lines.iter().map_while(|l| {
                let same = |c: &&crate::scene::SeamClosure| {
                    c.group == group && c.curve == l.curve && c.asked.from == l.from
                };
                set.iter().find(same).map(|c| l.start_mm + c.span[1])
            });
            let (lines, last) = along.fold((0, 0.0), |(n, _), end| (n + 1, end));
            if lines < of_group && (i != own || lines == 0) {
                continue;
            }
            let doc = self.doc.edges.closures();
            zip.before.clear();
            zip.before
                .extend(zip.track.lines.iter().map(|l| doc.get(l.curve)));
            (zip.lines, zip.from_mm) = (lines, last);
            zip.open_mm = first.span[0];
            // The document may have changed since the table was made, in the same frame.
            return zip.before[0].is_some();
        }
        false
    }

    /// The line the zip taken starts on.
    fn zip_head(&self) -> Option<CurveId> {
        Some(self.zip.track.lines.first()?.curve)
    }

    /// The `down` on the slider of the zip of `curve` on `piece` of the table.
    pub(super) fn slider_down_table(&mut self, edge: EdgeKey, at: DVec2) -> bool {
        if !self.take_slider(edge.curve) {
            return false;
        }
        let Some(x) = self
            .scene
            .pattern
            .along_track(&self.zip.track, edge.piece, at)
        else {
            return false;
        };
        self.zip.grab_mm = x;
        self.interaction.selection = self.zip_edge(Some(edge.piece));
        true
    }

    /// The edge the zip taken starts on, on `piece` if it has one.
    fn zip_edge(&self, piece: Option<PieceId>) -> Option<SelectionView> {
        let track = &self.zip.track;
        let pieces = || {
            let first = track.edges.iter().filter(|e| e.line == 0);
            first.filter_map(|e| self.scene.pattern.seam_piece(e.piece))
        };
        let piece = pieces().find(|&p| Some(p) == piece).or(pieces().next())?;
        let curve = self.zip_head()?;
        Some(SelectionView::Edge { piece, curve })
    }

    /// The `down` on the slider of the zip of `curve` on the body, at `at` (CSS px).
    pub(super) fn slider_down_body(&mut self, curve: CurveId, at: Vec2) -> bool {
        if !self.take_slider(curve) {
            return false;
        }
        let Some(x) = self.along_body(at) else {
            return false;
        };
        self.zip.grab_mm = x;
        let head = self.zip_head().unwrap_or(curve);
        self.interaction.selection = if self.interaction.mode == Mode::Pattern {
            self.zip_edge(None)
        } else {
            match self.doc.lines.curve(head) {
                Some(c) => Some(SelectionView::Curve {
                    id: head,
                    kind: c.kind,
                }),
                None => Some(SelectionView::Centre { curve: head }),
            }
        };
        true
    }

    /// The position on the way of the zip taken of the point of it seen nearest to `at`.
    fn along_body(&self, at: Vec2) -> Option<f64> {
        let track = &self.zip.track;
        let viewport = self.view.viewport().size_css();
        let picker = Picker::new(&self.scene.body, self.view.camera(), at, viewport);
        let pick = picker.nearest_on_polyline((&track.points, 0), false, f32::INFINITY)?;
        let i = pick.segment as usize;
        let (a, b) = (*track.mm.get(i)?, *track.mm.get(i + 1)?);
        Some(a + (b - a) * f64::from(pick.s))
    }

    /// The slider follows the pointer to `at` (CSS px) on the body.
    pub(super) fn slider_move_body(&mut self, gesture: GestureId, at: Vec2) {
        if let Some(x) = self.along_body(at) {
            self.drag_slider(gesture, x);
        }
    }

    /// The slider follows the pointer to `at` of the table, on `piece`.
    pub(super) fn slider_move_table(&mut self, gesture: GestureId, piece: PieceId, at: DVec2) {
        let pattern = &self.scene.pattern;
        if let Some(x) = pattern.along_track(&self.zip.track, piece, at) {
            self.drag_slider(gesture, x);
        }
    }

    /// The pointer is at `x` mm of the way of the zip taken: writes the closures of its lines.
    fn drag_slider(&mut self, gesture: GestureId, x: f64) {
        let travel = x - self.zip.grab_mm;
        let near = travel.abs() <= SLIDER_HOLD_MM;
        if near && !self.zip.moved {
            return;
        }
        self.zip.moved = true;
        self.zip.last_tap = None;
        let want = self.zip.from_mm + travel;
        let track = &self.zip.track;
        let limit = track.limit_mm;
        self.zip.held = track.held.filter(|_| want > limit + CLOSURE_STEP_MM / 2.0);
        let end = track.lines.iter().position(|l| {
            want <= l.start_mm + l.len_mm + CLOSURE_STEP_MM / 2.0 || l.start_mm >= limit
        });
        let end = end.unwrap_or(track.lines.len().saturating_sub(1));
        let head = self.zip.before.first().copied().flatten();
        let fly = head.is_some_and(|c| c.kind == ClosureKind::Fly);
        let end = if fly { 0 } else { end };
        let mut dirty = Dirty::NONE;
        let mut failed = None;
        for k in 0..self.zip.track.lines.len() {
            let line = self.zip.track.lines[k];
            let before = self.zip.before[k];
            let zip = |mm| Closure {
                from: line.from,
                mm,
                kind: ClosureKind::Zip,
            };
            let closure = if near {
                before
            } else if fly && k == 0 {
                Some(zip(Some(self.fly_length(want))).covered())
            } else if k < end {
                Some(zip(None))
            } else if k == end {
                Some(zip(self.length_in(k, want - line.start_mm)))
            } else {
                // Past the slider: what the line had, if it was not of this zip.
                before.filter(|_| k >= self.zip.lines)
            };
            let edit = Edit::SetClosure {
                curve: line.curve,
                closure,
            };
            match self.history.apply(&mut self.doc, edit, Some(gesture)) {
                Ok(d) => dirty |= d,
                Err(err) => {
                    failed = Some(err);
                    break;
                }
            }
        }
        self.changed(dirty);
        if let Some(err) = failed {
            self.reject(err.into(), format!("{err}: {:?}", EditLabel::SetClosure));
        }
    }

    /// The length a zip asks for in line `k` of its way when its slider is `at` mm along it:
    /// whole steps, at least one and no more than there are; `None` at the end of the line.
    fn length_in(&self, k: usize, at: f64) -> Option<f64> {
        let line = self.zip.track.lines[k];
        let from = if k == 0 { self.zip.open_mm } else { 0.0 };
        // A gathered seam further on ends the way inside the line.
        let room = line.most_mm.min(self.zip.track.limit_mm - line.start_mm);
        if room >= line.most_mm && at >= room - CLOSURE_STEP_MM / 2.0 {
            return None;
        }
        let steps = |mm: f64| mm / CLOSURE_STEP_MM;
        let most = (steps(room - from) + 1e-9).floor();
        let asked = steps(at - from).round();
        Some(asked.min(most).max(1.0) * CLOSURE_STEP_MM)
    }

    /// The length of a fly whose slider is `at` mm along its way: whole steps between its bounds.
    fn fly_length(&self, at: f64) -> f64 {
        let mm = self.length_in(0, at).unwrap_or(FLY_OPEN_MAX_MM);
        mm.clamp(FLY_OPEN_MIN_MM, FLY_OPEN_MAX_MM)
    }

    /// The `up` of the slider: a tap that follows another soon enough takes the zip away.
    pub(super) fn slider_up(&mut self, gesture: GestureId) {
        self.zip.held = None;
        if self.zip.moved {
            return;
        }
        let Some(head) = self.zip_head() else { return };
        let now = self.clock.map_or(0.0, |now| now());
        let last = self.zip.last_tap.take();
        if last.is_some_and(|(curve, at)| curve == head && now - at <= DOUBLE_TAP_MS) {
            self.take_zip(head, gesture);
        } else {
            self.zip.last_tap = Some((head, now));
        }
    }

    /// A gesture that is not on a slider: the next tap on one is a first tap.
    pub(super) fn forget_slider_tap(&mut self) {
        self.zip.last_tap = None;
    }

    /// The gesture on the slider ended without its `up`.
    pub(super) fn drop_slider(&mut self) {
        self.zip.held = None;
        self.zip.last_tap = None;
    }

    /// [`Command::SetZip`](crate::Command::SetZip).
    #[inline(never)]
    pub(super) fn set_zip(&mut self, curve: CurveId, on: bool, gesture: GestureId) {
        let has = self.doc.edges.closures().get(curve).is_some();
        if !on && !has {
            return;
        }
        if on {
            self.put_zip(curve, self.zip_makes_fly(curve), gesture);
        } else {
            self.take_zip(curve, gesture);
            self.end_gesture(gesture);
        }
    }

    /// The zip a tap puts on `curve`, in the step of `gesture`, which it ends; with `fly` covered by
    /// one, if a fly can be that long.
    pub(super) fn put_zip(&mut self, curve: CurveId, fly: bool, gesture: GestureId) {
        let Some(zips) = self.zips_of_tap(curve, fly) else {
            self.reject(RejectReason::UnknownId, format!("no seam on {}", curve.0));
            return;
        };
        let taken = self.doc.edges.closures().get(curve).is_some() || self.is_remedy(curve);
        if zips.is_empty() && taken {
            return;
        }
        let (worn, put) = (self.worn_with_elastic(), !zips.is_empty());
        for (of, closure) in zips {
            self.write_closure(of, Some(closure), gesture);
        }
        if worn && put {
            self.watch_zip(curve, gesture);
        }
        self.end_gesture(gesture);
    }

    /// The zips the check asks for, if one is on `curve`, with their lines: none otherwise.
    pub(super) fn zips_of_remedy(&mut self, curve: CurveId, fly: bool) -> Vec<(CurveId, Closure)> {
        let Some(remedy) = self.remedy_zip(curve) else {
            return Vec::new();
        };
        let parts = remedy.parts.into_iter().flatten().flatten();
        let zips = parts.map(|part| {
            let zip = Closure {
                from: part.from,
                mm: part.mm,
                kind: ClosureKind::Zip,
            };
            let of = part.curve;
            let fly = fly && of == curve || self.has_fly(of) || self.zip_makes_fly(of);
            (of, if fly { zip.covered() } else { zip })
        });
        zips.collect()
    }

    /// The zips a tap puts, with their lines; `None` if `curve` is no seam, none where it holds none.
    pub(super) fn zips_of_tap(
        &mut self,
        curve: CurveId,
        fly: bool,
    ) -> Option<Vec<(CurveId, Closure)>> {
        // On as many lines as it takes; also on one that has a zip too short.
        let remedy = self.zips_of_remedy(curve, fly);
        if !remedy.is_empty() {
            return Some(remedy);
        }
        // The zip promised does not hold: no other in its place.
        if self.doc.edges.closures().get(curve).is_some() || self.is_remedy(curve) {
            return Some(Vec::new());
        }
        let zip = self.first_zip(curve, fly)?;
        let holds = zip.first.problem.is_none();
        Some(
            holds
                .then_some((curve, zip.closure()))
                .into_iter()
                .collect(),
        )
    }

    /// The zip a tap puts on `curve` where the check proposes none there, with `fly` covered by one
    /// where that lets the wearer in: see `scene::pattern::way_in`.
    pub(super) fn first_zip(&mut self, curve: CurveId, fly: bool) -> Option<TapZip> {
        let plain_mm = self.first_zip_mm(curve, false);
        let fly_mm = fly.then(|| self.first_zip_mm(curve, true));
        let context = (
            self.settings_revision,
            self.mirror_on(),
            self.lang.to_print(),
        );
        let copies = if context.1 {
            &self.copies
        } else {
            &self.doc.mirrored
        };
        let scene = &mut self.scene;
        let input = trial_input(&scene.body, &scene.pieces, &self.doc, copies, context);
        let pattern = &mut scene.pattern;
        pattern.zip_of_tap(curve, (plain_mm, fly_mm), &input)
    }

    /// Whether the wearer, who gets in now, still does with `closure` on `curve`.
    pub(super) fn lets_in(&mut self, curve: CurveId, closure: Closure) -> bool {
        let context = (
            self.settings_revision,
            self.mirror_on(),
            self.lang.to_print(),
        );
        let copies = if context.1 {
            &self.copies
        } else {
            &self.doc.mirrored
        };
        let scene = &mut self.scene;
        let input = trial_input(&scene.body, &scene.pieces, &self.doc, copies, context);
        scene.pattern.lets_in(curve, closure, &input)
    }

    /// Takes the zip of `curve` away with those it goes on into, in the step of `gesture`.
    pub(super) fn take_zip(&mut self, curve: CurveId, gesture: GestureId) {
        for curve in self.lines_of_zip(curve) {
            self.write_closure(curve, None, gesture);
        }
    }

    /// The lines the zip of `curve` goes along, that last.
    pub(super) fn lines_of_zip(&self, curve: CurveId) -> Vec<CurveId> {
        let set = self.scene.pattern.closures().closures.iter();
        let own = set.clone().find(|c| c.curve == curve).copied();
        set.filter(|c| {
            own.is_some_and(|o| o.problem.is_none() && c.problem.is_none() && c.group == o.group)
        })
        .map(|c| c.curve)
        .filter(|&c| c != curve)
        .chain([curve])
        .collect()
    }

    pub(super) fn write_closure(
        &mut self,
        curve: CurveId,
        closure: Option<Closure>,
        gesture: GestureId,
    ) {
        let edit = Edit::SetClosure { curve, closure };
        match self.history.apply(&mut self.doc, edit, Some(gesture)) {
            Ok(dirty) => self.changed(dirty),
            Err(err) => self.reject(err.into(), format!("{err}: {:?}", EditLabel::SetClosure)),
        }
    }

    /// The chip "Cerniera" of the seam selected, after the table is brought up to date.
    pub(super) fn refresh_zip_chip(&mut self) {
        let key = self.chip_key(self.zip.held);
        if self.zip_chip_for == Some(key) {
            return;
        }
        self.zip_chip_for = Some(key);
        self.interaction.closure = self.zip_chip();
    }

    fn zip_chip(&mut self) -> Option<ClosureChip> {
        let curve = self.chip_curve()?;
        let held = self.zip.held;
        let set = self.scene.pattern.closures();
        let has = self.doc.edges.closures().get(curve).is_some();
        if let Some(own) = set.closures.iter().find(|c| c.curve == curve && has) {
            let holds = own.problem.is_none();
            let group = || {
                let of_zip = |c: &&crate::scene::SeamClosure| {
                    c.curve == curve || holds && c.problem.is_none() && c.group == own.group
                };
                set.closures.iter().filter(of_zip)
            };
            let short = group().find(|c| c.note == Some(crate::ClosureNote::Short));
            let end = group().find(|c| !c.leads_on).unwrap_or(own);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a float cast saturates: a file can ask for anything"
            )]
            let asked_cm = short
                .and_then(|c| c.asked.mm)
                .map(|mm| (mm / CLOSURE_STEP_MM).round() as u32);
            return Some(ClosureChip {
                curve,
                on: true,
                label_cm: if holds { own.label_cm() } else { 0 },
                whole: end.asked.mm.is_none(),
                asked_cm,
                place: own.place,
                problem: own.problem,
                note: short.or(Some(end)).and_then(|c| c.note),
                held,
                fly: self.fly_chip(curve),
                opens: None,
            });
        }
        let mut chip = ClosureChip {
            curve,
            on: false,
            label_cm: 0,
            whole: false,
            asked_cm: None,
            place: crate::ClosurePlace::Line,
            problem: None,
            note: None,
            held: None,
            fly: self.zip_makes_fly(curve).then_some(true),
            opens: None,
        };
        if self.zip_refused(curve) {
            chip.problem = Some(ClosureProblem::ShutOut);
        } else if let Some(zip) = self.remedy_zip(curve) {
            (chip.label_cm, chip.whole, chip.place) = (zip.label_cm, zip.whole, zip.place);
        } else if self.is_remedy(curve) {
            return None;
        } else {
            let zip = self.first_zip(curve, chip.fly.is_some())?;
            chip.fly = chip.fly.filter(|_| zip.fly);
            let first = zip.first;
            chip.whole = first.closure.mm.is_none();
            (chip.label_cm, chip.place) = (first.label_cm, first.place);
            chip.problem = first.problem;
            if chip.problem == Some(ClosureProblem::ShutOut) {
                chip.opens = self.found_centre();
            }
        }
        Some(chip)
    }
}
