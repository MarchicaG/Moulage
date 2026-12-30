//! The cuffs of the garment on the table (M10): which are asked, how much of the seam of the sleeve
//! the hand needs open, and what the view says of them. Their pieces are among those of the bands,
//! after the waistbands: the rules are in [`bands`](crate::scene::bands).

use mou_mesh::body::TrunkGirths;
use mou_mesh::body::passage::ADULT_HAND_MM;
use mou_pattern::rings::Rings;

use super::recycle_entry;
use super::{EntryBuffers, PatternInput, PatternScene, Slot, entry_pieces, of_last_cut};
use crate::lines::CurveId;
use crate::scene::bands::{BandSet, BandWork, BandsInput, CuffsInput};
use crate::scene::closures::CLOSURE_CLEAR_MM;
use crate::scene::entry::{CUFF_OPENS_MM, CuffSeam, EntryInput, Verdict, cuff_opening};
use crate::update::{BandEdgeView, CuffView};

impl EntryBuffers {
    /// Puts in `next` the cuffs of the document, right after its waistbands, with the body measured
    /// by [`EntryBuffers::read_body`]; `shown` are the bands before.
    pub(super) fn find_cuffs(
        &mut self,
        input: &PatternInput<'_>,
        (slots, seam_slot, gathers): (&[Slot], &[u32], &[f64]),
        trunk: &TrunkGirths,
        garment: &BandsInput<'_>,
        (shown, next): (&BandSet, &mut BandSet),
        ring_work: &mut BandWork,
    ) {
        let list = entry_pieces(slots, seam_slot, gathers, &mut self.pieces);
        let (body, cut) = (self.body.as_ref(), input.pieces.last_cut());
        let cut = cut.filter(|_| of_last_cut(slots, seam_slot, input));
        let asset = input.body.asset();
        let asked = CuffsInput {
            asset,
            hand_mm: body.map_or(ADULT_HAND_MM, |b| b.girths.hand.needed_mm()),
            flounce: input.doc_edges.flounces().one().map(|r| r.on),
        };
        let work = &mut self.work;
        let opens = |seam: &CuffSeam, rings: &Rings| {
            let Some((body, cut)) = body.zip(cut) else {
                // Not measured yet, or no hand to measure: the least.
                let room = seam.edge_mm >= CUFF_OPENS_MM + CLOSURE_CLEAR_MM;
                return room.then_some((CUFF_OPENS_MM, Verdict::Unknown));
            };
            let of = EntryInput {
                body,
                trunk,
                zones: &asset.zones,
                cut,
                mirror: input.mirror,
                pieces: &list,
                seams: garment.table,
                rings,
                bands: shown,
                openings: &self.openings,
                knit: input.knit,
            };
            cuff_opening(&of, seam, work)
        };
        next.find_cuffs(input.doc_edges.bands(), garment, &asked, ring_work, opens);
        self.pieces = recycle_entry(list);
    }
}

impl PatternScene {
    /// The lines the end of the sleeve along `curve` is made of; none if it is not one.
    pub(crate) fn sleeve_end(&self, curve: CurveId, out: &mut Vec<CurveId>) {
        out.clear();
        let slot = |piece: u32| {
            self.slots
                .get(*self.seam_slot.get(piece as usize)? as usize)
        };
        for &ring in self.entry.iter().flat_map(|e| e.sleeves.iter().flatten()) {
            out.clear();
            let edges = self.entry_ws.rings.edges_of(ring as usize).iter();
            out.extend(edges.filter_map(|e| {
                let edges = &slot(e.piece)?.fin.opened.edges;
                Some(CurveId(edges.get(e.edge as usize)?.curve))
            }));
            if out.contains(&curve) {
                out.sort_unstable();
                out.dedup();
                return;
            }
        }
        out.clear();
    }

    /// The cuffs of the view being built, what they are sewn to, and the lines of the ends of the
    /// sleeves, where one is offered.
    pub(super) fn refresh_cuffs(&mut self) {
        let slot = |piece: u32| {
            self.slots
                .get(*self.seam_slot.get(piece as usize)? as usize)
        };
        let view = &mut self.next_view;
        view.cuffable.clear();
        for &ring in self.entry.iter().flat_map(|e| e.sleeves.iter().flatten()) {
            let edges = self.entry_ws.rings.edges_of(ring as usize).iter();
            view.cuffable.extend(edges.filter_map(|e| {
                let edges = &slot(e.piece)?.fin.opened.edges;
                Some(CurveId(edges.get(e.edge as usize)?.curve))
            }));
        }
        view.cuffable.sort_unstable();
        view.cuffable.dedup();
        view.cuffs.clear();
        view.cuff_edges.clear();
        for (k, cuff) in (0..).zip(self.bands.cuffs()) {
            let (band, opening) = (&cuff.band, cuff.opening.as_ref());
            let held = cuff.problem.is_none();
            let seam = |s: u32| self.seam_table.seams.get(s as usize);
            view.cuffs.push(CuffView {
                curve: band.curve,
                height_mm: band.height_mm,
                len_mm: if held { band.piece.ring_mm } else { 0.0 },
                opens_mm: opening.map(|o| o.mm),
                opens_seam: opening.and_then(|o| Some(seam(o.seam)?.label)),
                pair: cuff.pair(),
                problem: cuff.problem,
                label: band.label,
            });
            let edges = band.sewn_edges().filter(|_| held);
            view.cuff_edges.extend(edges.filter_map(|(piece, edge)| {
                let piece = slot(piece)?.id;
                Some(BandEdgeView {
                    band: k,
                    piece,
                    edge,
                })
            }));
        }
    }
}
