//! What the taps offered for the line selected would take off the pattern, said before they are made
//! (`InteractionView.losses`): "this takes the flounce away".
//!
//! What to try is what the tap writes; what the pattern would then be is asked of the pattern
//! ([`PatternScene::losses`](crate::scene::pattern::PatternScene)). Looked for once for each selection
//! and each table, never in a gesture, and only on a garment that has something to lose.
//!
//! That first answer takes the pieces as they lie on the table. Where a tap lays one anew
//! ([`Tried::lays_anew`]: another centre straight, a hem let down at another centre) what holds is known
//! only once it lies so: a second table, of the garment as the tap would have it, does the work of the
//! first a slice at each frame, and its answer takes the place of the other ([`Engine::losses_pending`]).
//! So for an elastic where there is a pocket: the border it gathers is opened anew.

use super::Engine;
use super::collar::front_zip;
use super::elastic::opens;
use super::slit::slit_of;
use super::zip::ChipKey;
use crate::bands::{COLLAR_DEFAULT_MM, CUFF_DEFAULT_MM, ELASTIC_WAIST_MM, FACING_DEFAULT_MM};
use crate::doc::Document;
use crate::edit::Edit;
use crate::lines::CurveId;
use crate::pieces::{CentreKind, EdgeKey, Edges, Mirrored, PieceId};
use crate::scene::pattern::{PatternInput, PatternScene, Put, Tried};
use crate::scene::pieces::{CENTRE_BACK_BIT, CENTRE_FRONT_BIT};
use crate::scene::{BodyScene, PieceScene};
use crate::update::{Lost, SelectionView, TapLosses};

/// The band and the buttons a tap puts: any other would take the same away.
const BAND_MM: f64 = 40.0;
pub(super) const FIRST_BUTTON_MM: u8 = 15;

#[derive(Default)]
pub(super) struct LossState {
    for_key: Option<(ChipKey, Option<CurveId>)>,
    /// The settings of the document with those of a tap.
    edges: Edges,
    /// The copies of the pieces, as a tap would make them.
    copies: Mirrored,
    /// The taps after which a piece is laid again ([`Tried::lays_anew`]): what they take is known only
    /// once it lies so. The one being laid is the last.
    to_lay: Vec<Put>,
    /// The table on which it is laid, kept with its pieces for the next: made for the first.
    laid: Option<Box<PatternScene>>,
    /// The settings of `laid`, one more for each tap laid, and whether they are those of the last.
    laid_settings: u32,
    laying: bool,
}

/// What of a frame the pieces laid for a tap may take, ms: half of what those of the table may.
const LAY_BUDGET_MS: f64 = 4.0;

impl LossState {
    /// The next look is a new one, whatever is selected.
    pub fn forget(&mut self) {
        self.for_key = None;
        self.stop_laying();
    }

    fn stop_laying(&mut self) {
        self.to_lay.clear();
        self.laying = false;
    }

    /// Some tap is still being laid.
    pub fn pending(&self) -> bool {
        !self.to_lay.is_empty()
    }
}

impl Engine {
    /// After the chips and the table are brought up to date.
    pub(super) fn refresh_losses(&mut self, settle: bool) {
        let busy = self.history.open_gesture().is_some() || self.tool_gesture_open();
        if busy || !self.scene.pattern.settled() {
            // What is on the table changes: looked for again when it is still.
            if self.losses.pending() {
                self.losses.forget();
            }
            return;
        }
        let remedy = self.scene.pattern.entry().and_then(|e| e.remedy);
        let remedy = remedy.and_then(|r| Some(r.parts.first()?.as_ref()?.curve));
        let key = (self.chip_key(None), remedy);
        if self.losses.for_key == Some(key) {
            self.lay_taps(settle);
            return;
        }
        self.losses.stop_laying();
        self.losses.for_key = Some(key);
        self.interaction.buttons_shut = self.buttons_chip();
        let found = if self.scene.pattern.has_extras() {
            self.tap_losses(remedy)
        } else {
            TapLosses {
                elastic: self.elastic_loss(),
                ..TapLosses::default()
            }
        };
        self.interaction.losses = Some(found).filter(|l| *l != TapLosses::default());
    }

    /// Lays the pieces as the taps of `to_lay` would, a slice at each frame, and says what each takes away
    /// in place of what its trial could tell.
    fn lay_taps(&mut self, settle: bool) {
        let Some(&put) = self.losses.to_lay.last() else {
            return;
        };
        let _span = tracing::trace_span!("lay_tap").entered();
        let mut laid = self.losses.laid.take().unwrap_or_default();
        if !self.losses.laying {
            self.losses.laying = true;
            self.losses.laid_settings = self.losses.laid_settings.wrapping_add(1);
        }
        let settings = self.losses.laid_settings;
        let (clock, budget_ms) = (self.clock.filter(|_| !settle), self.budget(LAY_BUDGET_MS));
        let buttons = put.buttons().map(|(curve, mm)| {
            let along = self.pieces_along(curve).into_iter();
            let edges = along.map(move |piece| EdgeKey { piece, curve });
            (edges.collect::<Vec<_>>(), CentreKind::Buttons { mm })
        });
        let elastic = match put {
            Put::Elastic(curve, _) => Some(self.elastic_put(curve, &self.elastic.way)),
            _ => None,
        };
        let (edges, copies) = self.with_put(put, |edges| match put {
            Put::Elastic(..) => elastic.into_iter().for_each(|write| write(edges)),
            Put::Centre(edge, kind) => {
                edges.set_centre(edge, Some(kind));
            }
            Put::Buttons(..) | Put::Collar(..) => {
                if let Put::Collar(curve, _) = put {
                    edges.set_collar(curve, Some(COLLAR_DEFAULT_MM));
                }
                if let Some((on, kind)) = &buttons {
                    for &edge in on {
                        edges.set_centre(edge, Some(*kind));
                    }
                }
            }
            _ => {}
        });
        let mut input = input_with(
            (&self.scene.body, &self.scene.pieces),
            &self.doc,
            (&edges, &copies),
            (settings, self.mirror_on(), self.lang),
        );
        (input.clock, input.budget_ms) = (clock, budget_ms);
        laid.update(&input);
        (self.losses.edges, self.losses.copies) = (edges, copies);
        if laid.pending() == 0 && laid.settled() {
            let lost = self.scene.pattern.lost_on(&laid, put);
            let lost = Some(lost).filter(|lost| !lost.is_empty());
            let mut all = self.interaction.losses.unwrap_or_default();
            match put {
                Put::Centre(_, CentreKind::Fold) => all.fold = lost,
                Put::Centre(_, CentreKind::Seam) => all.seam = lost,
                Put::Centre(..) => all.open = lost,
                Put::Collar(..) => all.collar = lost,
                Put::Elastic(..) => {
                    // The centres it sews are known from its way.
                    let said = all.elastic.unwrap_or_default();
                    let mut now = lost.unwrap_or_default();
                    (now.buttons, now.open) = (now.buttons || said.buttons, said.open);
                    all.elastic = Some(now).filter(|lost| !lost.is_empty());
                }
                _ => all.buttons = lost,
            }
            self.interaction.losses = Some(all).filter(|l| *l != TapLosses::default());
            self.losses.to_lay.pop();
            self.losses.laying = false;
        }
        self.losses.laid = Some(laid);
    }

    fn tap_losses(&mut self, remedy: Option<CurveId>) -> TapLosses {
        let _span = tracing::trace_span!("tap_losses").entered();
        let mut out = TapLosses {
            remedy: remedy.and_then(|curve| self.zip_loss(curve)),
            ..TapLosses::default()
        };
        let offered = |c: Option<crate::ClosureChip>| {
            let chip = c.filter(|c| !c.on && c.problem.is_none());
            chip.map(|c| c.curve)
        };
        if let Some(curve) = offered(self.interaction.closure) {
            out.zip = self.zip_loss(curve);
        }
        if let Some(chip) = self.interaction.closure.filter(|c| c.on) {
            out.zip = self.no_zip_loss(chip.curve);
        }
        if let Some(curve) = offered(self.interaction.slit) {
            let slit = self.first_slit(curve).as_ref().and_then(slit_of);
            out.slit = slit.and_then(|slit| {
                self.loss(Put::Slit(curve), |edges| {
                    edges.set_slit(curve, Some(slit));
                })
            });
        }
        let pocket = self.interaction.pocket;
        if let Some(chip) = pocket.filter(|c| !c.on && c.problem.is_none()) {
            let curve = chip.curve;
            let first = self.first_pocket(curve).filter(|p| p.problem.is_none());
            out.pocket = first.and_then(|first| {
                self.loss(Put::Pocket(curve), |edges| {
                    edges.set_pocket(curve, Some(first.asked));
                })
            });
        }
        let curve = match self.interaction.selection {
            Some(SelectionView::Curve { id, .. }) => id,
            Some(SelectionView::Centre { curve } | SelectionView::Edge { curve, .. }) => curve,
            _ => return out,
        };
        if curve.is_centre() {
            // Where a part of the centre has them already, a tap puts them down the rest of it; and where
            // those there do not hold, others may.
            let pieces = self.scene.pattern.view().pieces.iter();
            let mut on = pieces.filter(|p| p.edges.iter().any(|e| e.curve == curve));
            let whole = on.all(|p| {
                let kind = self
                    .doc
                    .edges
                    .centre_kind(EdgeKey { piece: p.id, curve }, false);
                kind.button_mm().is_some()
            });
            let refused = self.scene.pattern.refuses_buttons(curve);
            // Those that would shut the wearer out take nothing away.
            if (!whole || refused) && self.interaction.buttons_shut.is_none() {
                out.buttons = self.loss(Put::Buttons(curve, FIRST_BUTTON_MM), |_| {});
            }
            if let Some(SelectionView::Edge { piece, .. }) = self.interaction.selection {
                let edge = EdgeKey { piece, curve };
                out.fold = self.centre_loss(edge, CentreKind::Fold);
                out.seam = self.centre_loss(edge, CentreKind::Seam);
                out.open = self.centre_loss(edge, CentreKind::Open);
            }
            return out;
        }
        self.border_losses(curve, &mut out);
        out.elastic = self.elastic_loss();
        out
    }

    /// What finishes the border `curve` is part of: a waistband, a facing, a collar, a cuff.
    fn border_losses(&mut self, curve: CurveId, out: &mut TapLosses) {
        // What takes the place of the elastic of the border takes it off, also where it does not hold
        // after it.
        let elastic = self.interaction.elastic.map(|chip| chip.curve);
        let elastic = elastic.filter(|&c| self.doc.edges.bands().elastic(c).is_some());
        let own = |c: CurveId| {
            let mut all = self.scene.pattern.view().elastics.iter();
            all.any(|e| e.curve == c && e.problem.is_none())
        };
        let holds = elastic.is_some_and(own);
        let no_elastic = |edges: &mut Edges| {
            if let Some(own) = elastic {
                edges.set_elastic(own, None);
            }
        };
        if self.doc.edges.bands().get(curve).is_none() {
            // One finish for an edge: the tap takes the facing away as well.
            let mut faced = self.scene.pattern.view().facings.iter();
            let faced = faced.any(|f| f.curve == curve && f.problem.is_none());
            out.band = self.loss(Put::Band(curve), |edges| {
                no_elastic(edges);
                edges.set_band(curve, Some(BAND_MM));
            });
            if holds || faced {
                let lost = out.band.get_or_insert_default();
                lost.elastic |= holds;
                lost.facing |= faced;
            }
        }
        if self.doc.edges.bands().facing(curve).is_none() {
            // One finish for a neckline: the tap takes the collar away, also where the facing does not
            // hold after it.
            let collar = self.scene.pattern.collar_beside(curve);
            out.facing = self.loss(Put::Facing(curve), |edges| {
                no_elastic(edges);
                if let Some(collar) = collar {
                    edges.set_collar(collar, None);
                }
                edges.set_facing(curve, Some(FACING_DEFAULT_MM));
            });
            if collar.is_some() {
                out.facing.get_or_insert_default().collar = true;
            }
            if holds {
                out.facing.get_or_insert_default().elastic = true;
            }
        }
        if let Some(chip) = self.interaction.collar.filter(|c| c.problem.is_none()) {
            let curve = chip.curve;
            out.collar = self.loss(Put::Collar(curve, chip.adds_buttons), |edges| {
                edges.set_collar(curve, Some(COLLAR_DEFAULT_MM));
            });
        }
        out.bias = self.bias_loss(curve);
        if let Some(mm) = self.interaction.collar.and_then(|c| c.zip_mm) {
            let (curve, front) = (
                CurveId::CENTRE_FRONT,
                self.pieces_along(CurveId::CENTRE_FRONT),
            );
            out.front_zip = self.loss(Put::FrontZip, |edges| {
                edges.set_closure(curve, Some(front_zip(mm)));
                for piece in front {
                    edges.set_centre(EdgeKey { piece, curve }, Some(CentreKind::Seam));
                }
            });
        }
        out.cuff = self.cuff_loss(holds, no_elastic);
    }

    /// What the strip on the bias takes the place of: only on a neckline is it one of the choices.
    fn bias_loss(&mut self, curve: CurveId) -> Option<Lost> {
        let finishes = self.finishes_of(curve);
        let view = self.scene.pattern.view();
        let neckline = finishes[0].is_some() || view.collarable.contains(&curve);
        if !neckline || finishes.iter().all(Option::is_none) {
            return None;
        }
        self.loss(Put::Bias, |edges| {
            for finish in finishes.into_iter().flatten() {
                match finish {
                    Edit::SetCollar { curve, .. } => {
                        edges.set_collar(curve, None);
                    }
                    Edit::SetFacing { curve, .. } => {
                        edges.set_facing(curve, None);
                    }
                    Edit::SetBand { curve, .. } => {
                        edges.set_band(curve, None);
                    }
                    _ => {}
                }
            }
        })
    }

    /// Of a cuff that is on, what goes with it when it is taken off: the sleeve ends elsewhere. Nothing
    /// for one that is refused. `holds`: the border has an elastic, that `no_elastic` takes off.
    fn cuff_loss(&mut self, holds: bool, no_elastic: impl Fn(&mut Edges)) -> Option<Lost> {
        let chip = self.interaction.cuff?;
        let curve = chip.curve;
        if self.doc.edges.bands().cuff(curve).is_some() {
            return self.loss(Put::NoCuff, |edges| {
                edges.set_cuff(curve, None);
            });
        }
        chip.problem.is_none().then_some(())?;
        let mut lost = self.loss(Put::Cuff(curve), |edges| {
            no_elastic(edges);
            edges.set_cuff(curve, Some(CUFF_DEFAULT_MM));
        });
        if holds {
            lost.get_or_insert_default().elastic = true;
        }
        lost
    }

    /// With what the tap itself takes off the border ([`super::elastic`]).
    fn elastic_loss(&mut self) -> Option<Lost> {
        let chip = self.interaction.elastic.filter(|c| c.problem.is_none())?;
        let curve = chip.curve;
        if self.doc.edges.bands().elastic(curve).is_some() {
            // Without it the garment opens in a seam again.
            return self.loss(Put::NoElastic, |edges| {
                edges.set_elastic(curve, None);
            });
        }
        // The chip has just read it.
        let way = std::mem::take(&mut self.elastic.way);
        if way.zips.is_empty()
            && way.slits.is_empty()
            && way.sewn().next().is_none()
            && !self.scene.pattern.has_extras()
        {
            self.elastic.way = way;
            return None;
        }
        // Buttons that do not hold are not seen to go: the centre is only open.
        let buttons = way.sewn().any(|c| self.scene.pattern.has_buttons(c));
        let write = self.elastic_put(curve, &way);
        let lost = self.loss(Put::Elastic(curve, way.open), write);
        let open = way.open.contains(&true);
        self.elastic.way = way;
        let mut lost = lost.unwrap_or_default();
        lost.buttons |= buttons;
        lost.open = open && !lost.buttons;
        Some(lost).filter(|lost| !lost.is_empty())
    }

    /// What an elastic on `curve` writes, with what it takes off by its `way`.
    fn elastic_put(
        &self,
        curve: CurveId,
        way: &crate::scene::pattern::ElasticWay,
    ) -> impl FnOnce(&mut Edges) + use<> {
        let zips = way.zips.iter().flat_map(|&zip| self.lines_of_zip(zip));
        let zips: Vec<CurveId> = zips.collect();
        let (slits, lines) = (way.slits.clone(), way.lines.clone());
        let sewn: Vec<CurveId> = way.sewn().collect();
        let pieces: Vec<PieceId> = self.doc.pieces.iter().map(|p| p.id).collect();
        move |edges| {
            edges.set_elastic(curve, Some(ELASTIC_WAIST_MM));
            for zip in zips {
                edges.set_closure(zip, None);
            }
            for slit in slits {
                edges.set_slit(slit, None);
            }
            for line in lines {
                edges.set_band(line, None);
                edges.set_cuff(line, None);
                edges.set_facing(line, None);
                if edges.flounces().one().is_some_and(|f| f.on == line) {
                    edges.set_flounce(line, None);
                }
            }
            for curve in sewn {
                for edge in pieces.iter().map(|&piece| EdgeKey { piece, curve }) {
                    if opens(edges, edge) {
                        edges.set_centre(edge, Some(CentreKind::Seam));
                    }
                }
            }
        }
    }

    /// Nothing for the chip that is on: nobody asks what it does.
    fn centre_loss(&mut self, edge: EdgeKey, kind: CentreKind) -> Option<Lost> {
        let bits = self.scene.pieces.centres(edge.piece);
        let both = bits == CENTRE_FRONT_BIT | CENTRE_BACK_BIT;
        if self.doc.edges.centre_kind(edge, both) == kind {
            return None;
        }
        self.loss(Put::Centre(edge, kind), |edges| {
            edges.set_centre(edge, Some(kind));
        })
    }

    fn zip_loss(&mut self, curve: CurveId) -> Option<Lost> {
        let zips = self.zips_of_tap(curve, self.zip_makes_fly(curve))?;
        let &(first, _) = zips.first()?;
        self.loss(Put::Zip(first), |edges| {
            for &(curve, zip) in &zips {
                edges.set_closure(curve, Some(zip));
            }
        })
    }

    /// What goes with the zip of `curve` when it is taken off: the garment opens in another seam.
    fn no_zip_loss(&mut self, curve: CurveId) -> Option<Lost> {
        let lines = self.lines_of_zip(curve);
        self.loss(Put::NoZip, |edges| {
            for curve in lines {
                edges.set_closure(curve, None);
            }
        })
    }

    /// What `put` would take away, with the settings of the document as `write` changes them.
    pub(super) fn loss(&mut self, put: Put, write: impl FnOnce(&mut Edges)) -> Option<Lost> {
        let tried = self.try_put(put, write);
        if tried.lays_anew && matches!(put, Put::Centre(..) | Put::Buttons(..) | Put::Collar(..)) {
            self.losses.to_lay.push(put);
        }
        // The border it gathers is as wide as the hips: a seam that goes on along it is gathered too.
        if matches!(put, Put::Elastic(..)) && self.scene.pattern.has_pockets() {
            self.losses.to_lay.push(put);
        }
        let lost = tried.lost;
        Some(lost).filter(|lost| !lost.is_empty())
    }

    /// What the pattern would be with `put`, with the settings of the document as `write` changes them.
    pub(super) fn try_put(&mut self, put: Put, write: impl FnOnce(&mut Edges)) -> Tried {
        let (edges, copies) = self.with_put(put, write);
        let input = input_with(
            (&self.scene.body, &self.scene.pieces),
            &self.doc,
            (&edges, &copies),
            (self.settings_revision, self.mirror_on(), self.lang),
        );
        let tried = self.scene.pattern.losses(put, &input);
        (self.losses.edges, self.losses.copies) = (edges, copies);
        tried
    }

    /// The settings of the document as `write` changes them for `put`, and the copies of the pieces: the
    /// buffers of the last ones, given back by who asks.
    fn with_put(&mut self, put: Put, write: impl FnOnce(&mut Edges)) -> (Edges, Mirrored) {
        let mut edges = std::mem::take(&mut self.losses.edges);
        edges.clone_from(&self.doc.edges);
        write(&mut edges);
        let mirror = self.mirror_on();
        let mut copies = std::mem::take(&mut self.losses.copies);
        copies.clone_from(if mirror {
            &self.copies
        } else {
            &self.doc.mirrored
        });
        let buttoned = put.buttons().map(|(centre, _)| centre);
        if mirror && put.moves_centre() {
            for &id in self.doc.pieces.ids() {
                copies.set(id, self.derived_copies(id, &edges, buttoned));
            }
        }
        (edges, copies)
    }
}

/// What the table is made of, with other settings.
fn input_with<'a>(
    (body, pieces): (&'a BodyScene, &'a PieceScene),
    doc: &'a Document,
    (edges, copies): (&'a Edges, &'a Mirrored),
    (settings_revision, mirror, lang): (u32, bool, crate::Lang),
) -> PatternInput<'a> {
    PatternInput {
        body,
        pieces,
        doc_pieces: &doc.pieces,
        doc_edges: edges,
        doc_mirrored: copies,
        settings_revision,
        active: true,
        focus: None,
        clock: None,
        budget_ms: 0.0,
        paced: false,
        hold: false,
        held: None,
        print: None,
        mirror,
        knit: doc.fabric == crate::FabricPreset::Jersey,
        lang: lang.to_print(),
    }
}
