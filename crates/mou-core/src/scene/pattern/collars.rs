//! The shirt collars of the garment on the table (M10): found at every finish before the bands and the
//! facings, which leave their necklines alone; cut last, when the laps they end with are cut and the
//! other letters are given. What a collar is, is in [`scene::collars`](crate::scene::collars).

use glam::DVec2;
use mou_pattern::allowance::{
    AllowanceWorkspace, Allowances, CutLine, Sewing, Wide, cut_line_wide,
};
use mou_pattern::collar::{CollarPart, STAND_MM};
use mou_pattern::lap::{ButtonSpec, Lap, LapError, LapInput, LapWorkspace, buttons, lap, lap_mm};
use mou_pattern::sheet::CentreSide;

use super::way_in::{WayIn, ZIP_STEPS};
use super::zip_lines::Cutting;
use super::{
    BandLists, PatternInput, PatternScene, Slot, blank_extra, gathers_of, held_laps, hooks, narrow,
    push_points, sides_of, to_u32,
};
use crate::bands::COLLAR_DEFAULT_MM;
use crate::closures::{CLOSURE_STEP_MM, FLY_OPEN_MAX_MM};
use crate::lines::CurveId;
use crate::pieces::Edges;
use crate::scene::bands::{BandWork, BandsInput};
use crate::scene::body::BodyScene;
use crate::scene::closures::along_edge;
use crate::scene::collars::{
    COLLAR_FRONT_BUTTON_MM, COLLAR_PARTS, CollarSet, CollarWork, CollarsInput, NO_COLLARS,
};
use crate::scene::entry::{Place, Verdict};
use crate::update::{BandEdgeView, CollarChip, CollarView, ExtraKind, Span};

/// An opening down the centre front, to ask of the garment as it is whether it lets the wearer in.
#[derive(Clone, Copy, Debug)]
pub(crate) enum FrontTrial {
    /// Buttons, as far as they go: not under the crotch.
    Buttons,
    /// A zip of so many millimetres.
    Zip(f64),
}

impl FrontTrial {
    /// How much of an edge of the centre can open, mm; `hooks`: it goes on under the crotch.
    pub(super) fn opens_mm(self, hooks: bool) -> f64 {
        match self {
            _ if !hooks => f64::INFINITY,
            Self::Buttons => 0.0,
            // As far down as a fly.
            Self::Zip(_) => FLY_OPEN_MAX_MM,
        }
    }

    pub(super) fn most_mm(self) -> f64 {
        match self {
            Self::Buttons => f64::INFINITY,
            Self::Zip(mm) => mm,
        }
    }
}

/// The collars as last found, the next ones, and what finds them.
#[derive(Default)]
pub(super) struct CollarState {
    pub set: CollarSet,
    pub next: CollarSet,
    pub work: CollarWork,
    trial: Trial,
}

impl CollarState {
    /// What tries buttons down a centre that has none.
    pub fn buttons(&mut self) -> &mut ButtonTrial {
        &mut self.trial.buttons
    }
}

/// A collar tried on another line, and the buttons it would need.
#[derive(Default)]
struct Trial {
    set: CollarSet,
    work: BandWork,
    buttons: ButtonTrial,
}

/// Buttons tried down a front that is closed.
#[derive(Default)]
pub(super) struct ButtonTrial {
    /// The cut line without a margin on the centre, as that of a buttoned one.
    widths: Vec<f64>,
    cut: CutLine,
    allowance: AllowanceWorkspace,
    lap: Lap,
    laps: LapWorkspace,
    at_mm: Vec<f64>,
}

impl CollarState {
    /// Whether there is nothing to find, and there was not.
    pub fn idle(&self, input: &PatternInput<'_>) -> bool {
        let none = input.doc_edges.bands().collars().len() == 0;
        none && self.set.is_empty() && self.next.is_empty()
    }

    /// Puts in `next` the collars of the document, on a `garment` that `rings` has read.
    pub fn find(
        &mut self,
        input: &PatternInput<'_>,
        garment: &BandsInput<'_>,
        rings: &BandWork,
        margin: impl Fn(u32, u32) -> Option<f64>,
    ) {
        let on = CollarsInput {
            asset: input.body.asset(),
            flounce: input.doc_edges.flounces().one().map(|r| r.on),
        };
        let asked = input.doc_edges.bands().collars();
        let work = (rings, &mut self.work);
        self.next.resolve(asked, garment, &on, work);
        self.next.set_margins(margin);
    }
}

impl PatternScene {
    /// What a tap on the collar of the line `curve` would do, as the garment is now; `None` if the line is
    /// no neckline, or has the collar of the document. A facing there gives way, and is not in the way.
    pub(crate) fn first_collar(
        &mut self,
        curve: CurveId,
        doc_edges: &Edges,
        body: &BodyScene,
        cutting: Cutting<'_>,
    ) -> Option<CollarChip> {
        let ws = &mut self.band_ws;
        ws.laps.clear();
        ws.laps.extend(held_laps(&self.laps.set, true));
        gathers_of(&self.slots, &self.seam_slot, doc_edges, &mut ws.gathers);
        sides_of(&self.slots, &self.seam_slot, &mut ws.sides);
        let edges = (ws.gathers.as_slice(), ws.sides.as_slice());
        let garment = (self.slots.as_slice(), self.seam_slot.as_slice());
        let lists = BandLists::of(&mut ws.lists, garment, edges, cutting.copies);
        let garment = BandsInput {
            table: &self.seam_table,
            pieces: &lists.ring_pieces,
            sides: &lists.piece_sides,
            unopened: &lists.unopened,
            bodies: &lists.bodies,
            laps: &ws.laps,
            collars: &NO_COLLARS,
            closures: &self.closures,
            slits: &self.slits.set,
            flies: self.flies.found(),
            found: if self.closures.chosen() {
                &[]
            } else {
                &self.openings
            },
            mirror: cutting.mirror,
            hems: &lists.hems,
        };
        let on = CollarsInput {
            asset: body.asset(),
            flounce: doc_edges.flounces().one().map(|r| r.on),
        };
        let CollarState {
            set, work, trial, ..
        } = &mut self.collars;
        let Trial {
            set: tried,
            work: rings,
            buttons: trial,
        } = trial;
        rings.read(&garment);
        let slots = (self.slots.as_slice(), self.seam_slot.as_slice());
        let mut takes =
            |piece: u32, edge: u32| trial.down_the_front(slots, &garment, body, (piece, edge));
        let own = (curve, COLLAR_DEFAULT_MM);
        let chip = tried.first(own, &garment, &on, (rings, work), &mut takes);
        ws.lists = lists.recycle();
        let on_it = |ring: Option<u32>| ring.is_some_and(|ring| set.collared(ring));
        let there = set.collars().iter().any(|c| c.curve == curve);
        chip.filter(|(_, ring)| !there && !on_it(*ring))
            .map(|(chip, _)| chip)
    }

    /// Whether the garment on the table, that can be put on now, no more could with buttons down the
    /// front in place of the opening found by itself; `None` if it cannot be said yet.
    pub(crate) fn buttons_shut_out(&mut self, input: &PatternInput<'_>) -> Option<bool> {
        let now = self.entry.as_ref()?.verdict;
        if now == Verdict::No {
            return Some(false);
        }
        let then = self.check_entry(input, Some(WayIn::Front(FrontTrial::Buttons)))?;
        Some(then.verdict == Verdict::No)
    }

    /// The shortest zip down the front from the neckline that lets the wearer in, and a step more, mm;
    /// `None` if none does. The longer it is the easier it gets, so it is found by halves.
    pub(crate) fn front_zip(&mut self, input: &PatternInput<'_>) -> Option<f64> {
        let step = |k: u32| f64::from(k) * CLOSURE_STEP_MM;
        let mut with = |k: u32| {
            let trial = self.check_entry(input, Some(WayIn::Front(FrontTrial::Zip(step(k)))));
            trial.map_or(Verdict::Unknown, |e| e.verdict)
        };
        let (mut low, mut high) = (0, ZIP_STEPS);
        let most = with(high);
        if matches!(most, Verdict::No | Verdict::Unknown) {
            return None;
        }
        while high - low > 1 {
            let k = u32::midpoint(low, high);
            let own = with(k);
            if own == most || own == Verdict::Yes {
                high = k;
            } else {
                low = k;
            }
        }
        // The pattern is of all the sizes, and one of them may want a step more.
        Some(step((high + 1).min(ZIP_STEPS)))
    }

    /// Cuts the collars found, now that the laps are cut and the other letters are given. `true` if
    /// anything of them changed.
    pub(super) fn cut_collars(&mut self) -> bool {
        if self.collars.next.is_empty() && self.collars.set.is_empty() {
            return false;
        }
        let label = self.after_flies_label();
        let CollarState {
            set, next, work, ..
        } = &mut self.collars;
        next.set_labels(label);
        let changed = next != set;
        if changed {
            next.cut(work);
            std::mem::swap(set, next);
            // What is found is found again at every finish while the document has a collar.
            if set.is_empty() {
                next.clear();
            }
        }
        changed
    }

    /// The first letter after those of the flies: that of the collars.
    pub(super) fn after_flies_label(&self) -> u32 {
        let bags = self.pockets.set.pockets.iter();
        let bags = bags.filter(|p| p.problem.is_none()).count();
        self.free_label() + to_u32(bags + self.flies.set.held().count())
    }

    /// The first letter after those of the collars: that of the flounce.
    pub(super) fn after_collars_label(&self) -> u32 {
        self.after_flies_label() + to_u32(COLLAR_PARTS * self.collars.set.held().count())
    }

    /// The collars of the view being built, what they are sewn to, the lines of the neckline, where one
    /// is offered, and their pieces on the table after those of the flies.
    pub(super) fn refresh_collars(&mut self) {
        let first = self.first_collar_part();
        let (slots, seam_slot) = (&self.slots, &self.seam_slot);
        let slot = |piece: u32| slots.get(*seam_slot.get(piece as usize)? as usize);
        let set = &self.collars.set;
        let (view, geometry) = (&mut self.next_view, &mut self.next_geometry);
        view.collarable.clear();
        let entry = self.entry.as_ref().filter(|_| self.entry_ws.mirrored);
        let borders = entry.into_iter().flat_map(|e| e.finish.iter().flatten());
        for border in borders.filter(|b| b.at == Place::Neckline) {
            let edges = self.entry_ws.rings.edges_of(border.ring as usize).iter();
            view.collarable.extend(edges.filter_map(|e| {
                let edges = &slot(e.piece)?.fin.opened.edges;
                Some(CurveId(edges.get(e.edge as usize)?.curve))
            }));
        }
        view.collarable.sort_unstable();
        view.collarable.dedup();
        view.collars.clear();
        view.collar_edges.clear();
        for (k, own) in (0..).zip(set.collars()) {
            view.collars.push(CollarView {
                curve: own.curve,
                problem: own.problem,
                labels: own.labels,
                sewn_mm: own.sewn_mm,
                lap_mm: own.lap_mm,
            });
            let edges = own.sewn_edges();
            view.collar_edges.extend(edges.filter_map(|(piece, edge)| {
                let piece = slot(piece)?.id;
                Some(BandEdgeView {
                    band: k,
                    piece,
                    edge,
                })
            }));
        }
        for (i, cut) in (first..).zip(set.parts()) {
            let origin = cut.room()[0];
            let at = self.at.get(self.slots.len() + i).copied();
            let at = at.unwrap_or(DVec2::ZERO) + origin;
            if i == view.extras.len() {
                view.extras.push(blank_extra());
            }
            let extra = &mut view.extras[i];
            let own = &set.collars()[cut.collar as usize];
            let part;
            (part, extra.kind, extra.height_mm) = match cut.part {
                CollarPart::Stand => (0, ExtraKind::CollarStand, STAND_MM),
                CollarPart::Fall => (1, ExtraKind::Collar, own.fall_mm),
            };
            (extra.band, extra.part, extra.parts) = (cut.collar, 0, 1);
            (*cut.name).clone_into(&mut extra.name);
            extra.label = own.labels[part];
            extra.at_mm = [narrow(at.x), narrow(at.y)];
            extra.len_mm = cut.piece.edges[0].len_mm;
            extra.outline = push_points(geometry, cut.piece.points.iter().copied(), origin);
            extra.cut_line = push_points(geometry, cut.cut.points.iter().copied(), origin);
            extra.fold = cut.fold().map_or_else(Span::default, |line| {
                push_points(geometry, line.into_iter(), origin)
            });
            extra.grain = push_points(geometry, cut.piece.grain.into_iter(), origin);
            let strokes = cut.marks.iter().flat_map(|m| [m.from, m.to]);
            extra.notches = push_points(geometry, strokes, origin);
            let middle = along_edge(&cut.piece, 0, 0.5 * extra.len_mm);
            let middle = middle.map_or(DVec2::ZERO, |(at, _)| at - origin);
            extra.letter_mm = [narrow(middle.x), narrow(middle.y)];
        }
    }
}

impl ButtonTrial {
    /// Whether the centre front, closed, takes [`COLLAR_FRONT_BUTTON_MM`] all along as
    /// [`PatternScene::plan_laps`] would find it, up to the neckline that `(piece, edge)` of it ends
    /// at. Under the crotch it stays sewn, and the others go on without that stretch. A seam is laid
    /// anew when it is buttoned: who puts them looks again (`engine::collar`).
    fn down_the_front(
        &mut self,
        (slots, seam_slot): (&[Slot], &[u32]),
        garment: &BandsInput<'_>,
        body: &BodyScene,
        neck: (u32, u32),
    ) -> bool {
        let mm = f64::from(COLLAR_FRONT_BUTTON_MM);
        let (mut long_mm, mut reaches) = (0.0, false);
        for (piece, sides) in (0..).zip(garment.sides) {
            let slot = seam_slot.get(piece as usize);
            let Some(slot) = slot.and_then(|&i| slots.get(i as usize)) else {
                return false;
            };
            let front = (0..).zip(*sides);
            for (edge, _) in front.filter(|(_, side)| **side == Some(CentreSide::Front)) {
                if hooks(&slot.mesh, edge as usize, body) {
                    continue;
                }
                let mut zips = garment.closures.edges.iter().chain(&garment.slits.edges);
                if zips.any(|e| (e.piece, e.edge) == (piece, edge)) || !self.lap_on(slot, edge, mm)
                {
                    return false;
                }
                long_mm += slot.fin.opened.edges[edge as usize].len_mm;
                reaches |= (piece, edge) == neck;
            }
        }
        let spec = ButtonSpec {
            mm,
            bust_at_mm: None,
            to_hem: false,
            seams_at_mm: &[],
        };
        reaches && buttons(long_mm, &spec, &mut self.at_mm).is_ok()
    }

    /// Whether edge `edge` of `slot` takes the lap of buttons of `mm`.
    fn lap_on(&mut self, slot: &Slot, edge: u32, mm: f64) -> bool {
        match self.laps_on((slot, &slot.fin.wide), std::iter::once((edge, mm))) {
            Ok(()) => true,
            // A seam may curve on the table; with buttons it is laid straight, as a fold is.
            Err((_, LapError::Bent)) => {
                !slot.fin.folds.get(edge as usize).is_some_and(|fold| *fold)
            }
            Err((_, why)) => {
                tracing::debug!(?why, "no buttons for a collar");
                false
            }
        }
    }

    /// Cuts the laps of the buttons `on` the edges of `slot`, each of so many mm, one after the other as
    /// [`PatternScene::cut_laps`] does; `wide` are its wide margins. The first edge that takes none, and
    /// why.
    pub fn laps_on(
        &mut self,
        (slot, wide): (&Slot, &[Wide]),
        on: impl Iterator<Item = (u32, f64)> + Clone,
    ) -> Result<(), (u32, LapError)> {
        let fin = &slot.fin;
        self.widths.clone_from(&fin.widths);
        for (edge, _) in on.clone() {
            if let Some(own) = self.widths.get_mut(edge as usize) {
                *own = 0.0;
            }
        }
        let allowances = Allowances {
            widths: &self.widths,
            centre_x: fin.centre_x,
            centre: slot.centre_kinds(),
        };
        let sewing = Sewing {
            legs: &fin.legs,
            free: &fin.raw,
        };
        let (cut, ws) = (&mut self.cut, &mut self.allowance);
        let made = cut_line_wide(&fin.opened, allowances, sewing, wide, ws, cut);
        for (edge, mm) in on {
            if made.is_err() {
                return Err((edge, LapError::Shape));
            }
            let of = LapInput {
                outline: &fin.opened,
                cut: &self.cut,
                edge,
                lap_mm: lap_mm(mm),
            };
            lap(&of, &mut self.laps, &mut self.lap).map_err(|why| (edge, why))?;
            std::mem::swap(&mut self.cut, &mut self.lap.cut);
        }
        Ok(())
    }
}
