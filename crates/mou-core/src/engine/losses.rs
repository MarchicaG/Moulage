//! What the taps offered for the line selected would take off the pattern, said before they are made
//! (`InteractionView.losses`): "this takes the flounce away".
//!
//! What to try is what the tap writes; what the pattern would then be is asked of the pattern
//! ([`PatternScene::losses`](crate::scene::pattern::PatternScene)). Looked for once for each selection
//! and each table, never in a gesture, and only on a garment that has something to lose.

use super::Engine;
use super::collar::front_zip;
use super::slit::slit_of;
use super::zip::ChipKey;
use crate::bands::{COLLAR_DEFAULT_MM, CUFF_DEFAULT_MM, FACING_DEFAULT_MM};
use crate::lines::CurveId;
use crate::pieces::{CentreKind, EdgeKey, Edges, Mirrored};
use crate::scene::pattern::{PatternInput, Put, Tried};
use crate::scene::pieces::{CENTRE_BACK_BIT, CENTRE_FRONT_BIT};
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
}

impl LossState {
    /// The next look is a new one, whatever is selected.
    pub fn forget(&mut self) {
        self.for_key = None;
    }
}

impl Engine {
    /// After the chips and the table are brought up to date.
    pub(super) fn refresh_losses(&mut self) {
        let busy = self.history.open_gesture().is_some() || self.tool_gesture_open();
        if busy || !self.scene.pattern.settled() {
            return;
        }
        let remedy = self.scene.pattern.entry().and_then(|e| e.remedy);
        let remedy = remedy.and_then(|r| Some(r.parts.first()?.as_ref()?.curve));
        let key = (self.chip_key(None), remedy);
        if self.losses.for_key == Some(key) {
            return;
        }
        self.losses.for_key = Some(key);
        self.interaction.buttons_shut = self.buttons_chip();
        let found = if self.scene.pattern.has_extras() {
            self.tap_losses(remedy)
        } else {
            TapLosses::default()
        };
        self.interaction.losses = Some(found).filter(|l| *l != TapLosses::default());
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
        if self.doc.edges.bands().get(curve).is_none() {
            out.band = self.loss(Put::Band(curve), |edges| {
                edges.set_band(curve, Some(BAND_MM));
            });
        }
        if self.doc.edges.bands().facing(curve).is_none() {
            // One finish for a neckline: the tap takes the collar away, also where the facing does not
            // hold after it.
            let collar = self.scene.pattern.collar_beside(curve);
            out.facing = self.loss(Put::Facing(curve), |edges| {
                if let Some(collar) = collar {
                    edges.set_collar(collar, None);
                }
                edges.set_facing(curve, Some(FACING_DEFAULT_MM));
            });
            if collar.is_some() {
                out.facing.get_or_insert_default().collar = true;
            }
        }
        if let Some(chip) = self.interaction.collar.filter(|c| c.problem.is_none()) {
            let curve = chip.curve;
            out.collar = self.loss(Put::Collar(curve, chip.adds_buttons), |edges| {
                edges.set_collar(curve, Some(COLLAR_DEFAULT_MM));
            });
        }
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
        out.cuff = self.cuff_loss();
        out
    }

    /// Nothing for a cuff that is on, or refused.
    fn cuff_loss(&mut self) -> Option<Lost> {
        let chip = self.interaction.cuff.filter(|c| c.problem.is_none())?;
        let curve = chip.curve;
        if self.doc.edges.bands().cuff(curve).is_some() {
            return None;
        }
        self.loss(Put::Cuff(curve), |edges| {
            edges.set_cuff(curve, Some(CUFF_DEFAULT_MM));
        })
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

    /// What `put` would take away, with the settings of the document as `write` changes them.
    pub(super) fn loss(&mut self, put: Put, write: impl FnOnce(&mut Edges)) -> Option<Lost> {
        let lost = self.try_put(put, write).lost;
        Some(lost).filter(|lost| !lost.is_empty())
    }

    /// What the pattern would be with `put`, with the settings of the document as `write` changes them.
    pub(super) fn try_put(&mut self, put: Put, write: impl FnOnce(&mut Edges)) -> Tried {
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
        let input = PatternInput {
            body: &self.scene.body,
            pieces: &self.scene.pieces,
            doc_pieces: &self.doc.pieces,
            doc_edges: &edges,
            doc_mirrored: &copies,
            settings_revision: self.settings_revision,
            active: true,
            focus: None,
            clock: None,
            budget_ms: 0.0,
            paced: false,
            hold: false,
            held: None,
            print: None,
            mirror,
            knit: self.doc.fabric == crate::FabricPreset::Jersey,
            lang: self.lang.to_print(),
        };
        let tried = self.scene.pattern.losses(put, &input);
        (self.losses.edges, self.losses.copies) = (edges, copies);
        tried
    }
}
