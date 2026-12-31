//! The slits of the garment on the table (M8, "Tappa spacco"): resolved at every finish after
//! the zips and the opening found by itself, which bound them. The rules are in
//! [`closures::slits`](crate::scene::closures::slits).

use glam::Vec3A;
use mou_pattern::allowance::Wide;

use super::zip_lines::{Cutting, closure_pieces};
use super::{PatternInput, PatternScene, margin};
use crate::lines::CurveId;
use crate::pieces::EdgeKey;
use crate::refs::RefLineKey;
use crate::scene::body::BodyScene;
use crate::scene::closures::slits::{
    SLIT_ABOVE_MM, SLIT_ALLOWANCE_MM, SlitBounds, first_slit, resolve_slits,
};
use crate::scene::closures::track::FirstZip;
use crate::scene::closures::{ClosureSet, ClosureWork};
use crate::update::{ClosurePlace, SewingStepKind, SewingStepView};

/// The slits as last found, the next ones, and the buffers that find them.
#[derive(Default)]
pub(super) struct SlitState {
    pub set: ClosureSet,
    next: ClosureSet,
    trial: ClosureSet,
    pub work: ClosureWork,
    path: (Vec<Vec3A>, Vec<f64>),
}

/// The height of the line of the hips on the body, mm; NaN without one.
pub(super) fn hip_height(body: &BodyScene) -> f64 {
    line_height(body, RefLineKey::Hips)
}

/// The mean height of a line of the body, mm; NaN without it.
pub(super) fn line_height(body: &BodyScene, key: RefLineKey) -> f64 {
    let line = body.ref_line(key).points;
    #[expect(clippy::cast_precision_loss, reason = "a few hundred points")]
    let count = line.len() as f64;
    line.iter().map(|p| f64::from(p.y)).sum::<f64>() / count
}

impl PatternScene {
    /// The slits of the document, as last found: `piece` in it is the index in the seam table.
    pub fn slits(&self) -> &ClosureSet {
        &self.slits.set
    }

    /// The centre left open down to the hips by [`PatternScene::openings`] alone.
    fn found_place(&self) -> Option<ClosurePlace> {
        let found = self.openings.first().filter(|_| !self.closures.chosen())?;
        Some(if found.back {
            ClosurePlace::CentreBack
        } else {
            ClosurePlace::CentreFront
        })
    }

    /// Reads the slits of the document on the seams, the zips and the opening just found, and
    /// tells every slot where its margin is that of a slit. `true` if anything of them changed.
    pub(super) fn find_slits(&mut self, input: &PatternInput<'_>) -> bool {
        // The pockets add theirs after.
        for slot in &mut self.slots {
            slot.fin.next_wide.clear();
        }
        let doc = input.doc_edges.closures().slits();
        if doc.len() == 0 && self.slits.set.closures.is_empty() {
            return false;
        }
        let bounds = SlitBounds {
            hip_y: hip_height(input.body),
            zips: &self.closures,
            found: self.found_place(),
        };
        let state = &mut self.slits;
        resolve_slits(
            doc,
            &self.seam_table,
            input.mirror,
            &closure_pieces(&self.slots, &self.seam_slot, input.doc_mirrored),
            bounds,
            &mut state.work,
            &mut state.path,
            &mut state.next,
        );
        for e in &mut state.next.edges {
            let slot = self
                .seam_slot
                .get(e.piece as usize)
                .and_then(|&i| self.slots.get_mut(i as usize));
            let Some(slot) = slot else { continue };
            let (id, fin) = (slot.id, &mut slot.fin);
            let Some(own) = fin.opened.edges.get(e.edge as usize) else {
                continue;
            };
            let key = EdgeKey {
                piece: id,
                curve: CurveId(own.curve),
            };
            let zip = fin.zip.get(e.edge as usize) == Some(&true);
            e.margin_mm = margin(input.doc_edges, key, zip).max(SLIT_ALLOWANCE_MM);
            // The slit and a little more, from the chain to the edge.
            let of = &state.next.closures[e.closure as usize];
            let past = of.span[1] + SLIT_ABOVE_MM;
            // Of a side, the other is sewn all the way and is cut from the same drawing: it
            // needs the notches.
            let twice = matches!(of.place, ClosurePlace::Left | ClosurePlace::Right);
            let open = e.open_mm.filter(|_| !twice);
            let [a, b] = e.chain_mm;
            let on_edge = |x: f64| ((x - a) / (b - a)).clamp(0.0, 1.0) * own.len_mm;
            let (x, y) = (on_edge(0.0), on_edge(past));
            if x < y || y < x {
                fin.next_wide.push(Wide {
                    edge: e.edge,
                    span_mm: [x.min(y), x.max(y)],
                    width: e.margin_mm,
                    open_mm: open.unwrap_or_default(),
                });
            }
        }
        let changed = state.next != state.set;
        if changed {
            std::mem::swap(&mut state.set, &mut state.next);
        }
        changed
    }

    /// The slit `mm` long, or as long as there is room for, that a tap puts on line `curve`
    /// ([`first_slit`]); `None` if the line is not sewn on the table.
    pub(crate) fn first_slit(
        &mut self,
        curve: CurveId,
        mm: f64,
        body: &BodyScene,
        cutting: Cutting<'_>,
    ) -> Option<FirstZip> {
        let bounds = SlitBounds {
            hip_y: hip_height(body),
            zips: &self.closures,
            found: self.found_place(),
        };
        let state = &mut self.slits;
        let piece = closure_pieces(&self.slots, &self.seam_slot, cutting.copies);
        let banded = |trial: &ClosureSet| self.bands.meets(&self.band_ws.work, trial);
        first_slit(
            curve,
            mm,
            &self.seam_table,
            cutting.mirror,
            &piece,
            bounds,
            &banded,
            &mut state.work,
            &mut state.path,
            &mut state.trial,
        )
    }
}

/// Puts in `sewing` a step for every slit that holds: right before the hem, which is turned up
/// over its two edges.
pub(super) fn slit_steps(set: &ClosureSet, sewing: &mut Vec<SewingStepView>) {
    for (k, _) in (0..)
        .zip(&set.closures)
        .filter(|(_, c)| c.problem.is_none())
    {
        let hem = sewing.iter().rposition(|s| s.kind == SewingStepKind::Hem);
        sewing.insert(
            hem.unwrap_or(sewing.len()),
            SewingStepView {
                kind: SewingStepKind::Slit,
                label: 0,
                count: 0,
                opening: None,
                closure: Some(k),
                place: None,
                bias: None,
                elastic: None,
            },
        );
    }
}
