//! The zips of the garment for who draws and drags them (M8-T10): where they are on the body,
//! the way each can go, on the body and on the table, and the first zip of a seam without one.
//! The rules are in [`closures`](crate::scene::closures) and
//! [`track`](crate::scene::closures::track); here the pieces of the table are given to them.

use std::ops::Range;

use glam::{DVec2, Vec3A};

use mou_pattern::rings::Place as RingPlace;

use super::{PatternInput, PatternScene, Slot, centre_view};
use crate::closures::{ClosureFrom, Closures};
use crate::lines::CurveId;
use crate::pieces::{Copies, Mirrored, PieceId};
use crate::scene::closures::track::{FirstZip, RemedyZip, Track, first_zip, remedy_zip};
use crate::scene::closures::{ClosurePiece, ClosureSet};
use crate::scene::entry::{MAX_PARTS, RemedyPart};
use crate::update::ClosurePlace;

/// A zip on the body.
#[derive(Clone, Debug, PartialEq)]
pub struct ZipLine {
    /// The line of its closure.
    pub curve: CurveId,
    /// The stretch that opens: its points in [`ZipLines::points`].
    pub points: Range<usize>,
    /// Where the slider is; `None` if the zip goes on into the one of another line.
    pub slider: Option<Vec3A>,
    /// On the left of the wearer only, of a seam that is there twice.
    pub left: bool,
}

/// The zips of the garment on the body, those that do not hold left out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ZipLines {
    pub points: Vec<Vec3A>,
    pub lines: Vec<ZipLine>,
}

/// The zips on the body, and the buffers of this module.
#[derive(Default)]
pub(super) struct ZipState {
    shown: ZipLines,
    next: ZipLines,
    revision: u32,
    path: (Vec<Vec3A>, Vec<f64>),
    trial: Closures,
    trial_set: ClosureSet,
}

/// How the pieces are cut and whether the mirror reflects, as in [`PatternInput`].
#[derive(Clone, Copy)]
pub(crate) struct Cutting<'a> {
    pub copies: &'a Mirrored,
    pub mirror: bool,
}

/// The pieces of the seam table as the closures read them.
pub(super) fn closure_pieces<'a>(
    slots: &'a [Slot],
    seam_slot: &'a [u32],
    copies: &'a Mirrored,
) -> impl Fn(u32) -> Option<ClosurePiece<'a>> + 'a {
    move |k| {
        let slot = slots.get(*seam_slot.get(k as usize)? as usize)?;
        Some(ClosurePiece {
            mesh: &slot.mesh,
            outline: &slot.fin.opened,
            centre: centre_view(&slot.shown.print, slot.outline.edges.len()),
            buttons: slot.centre_buttons(),
            pos: &slot.pos,
            pair: copies.copies(slot.id) == Copies::MirroredPair,
        })
    }
}

impl PatternScene {
    /// The zips on the body, as of the last finish.
    pub fn zip_lines(&self) -> &ZipLines {
        &self.zips.shown
    }

    /// Grows by one (wrapping) whenever [`PatternScene::zip_lines`] changes.
    pub fn zip_revision(&self) -> u32 {
        self.zips.revision
    }

    /// Reads where the zips are on the body, right after the closures were resolved.
    pub(super) fn refresh_zip_lines(&mut self, input: &PatternInput<'_>) {
        let zips = &mut self.zips;
        let next = &mut zips.next;
        next.points.clear();
        next.lines.clear();
        let piece = closure_pieces(&self.slots, &self.seam_slot, input.doc_mirrored);
        for (i, c) in self.closures.closures.iter().enumerate() {
            if c.problem.is_some() {
                continue;
            }
            let from = next.points.len();
            let (path, points) = (&mut zips.path, &mut next.points);
            let work = &self.closure_ws;
            work.open_path(i, c.span, &self.seam_table, &piece, path, points);
            next.lines.push(ZipLine {
                curve: c.curve,
                points: from..next.points.len(),
                slider: next.points.last().copied().filter(|_| !c.leads_on),
                left: c.place == ClosurePlace::Left,
            });
        }
        if zips.next != zips.shown {
            std::mem::swap(&mut zips.next, &mut zips.shown);
            zips.revision = zips.revision.wrapping_add(1);
        }
    }

    /// The way of a zip from end `from` of line `curve` ([`Track`]); `false` if the line is not
    /// sewn on the table.
    pub(crate) fn zip_track(
        &mut self,
        curve: CurveId,
        from: ClosureFrom,
        cutting: Cutting<'_>,
        out: &mut Track,
    ) -> bool {
        let piece = closure_pieces(&self.slots, &self.seam_slot, cutting.copies);
        self.closure_ws
            .track(curve, from, &self.seam_table, &piece, out)
    }

    /// The zip `mm` long, or as long as fits, that a tap puts on line `curve`
    /// ([`first_zip`]); `None` if the line is not sewn on the table.
    pub(crate) fn first_zip(
        &mut self,
        curve: CurveId,
        mm: f64,
        doc: &Closures,
        cutting: Cutting<'_>,
    ) -> Option<FirstZip> {
        let on_hem = self.on_hem(curve);
        let piece = closure_pieces(&self.slots, &self.seam_slot, cutting.copies);
        first_zip(
            curve,
            (mm, on_hem),
            doc,
            &self.seam_table,
            cutting.mirror,
            &piece,
            &mut self.closure_ws,
            (&mut self.zips.trial, &mut self.zips.trial_set),
        )
    }

    /// Whether an end of the seam along `curve` is on a hem ([`Entry::hems`]).
    ///
    /// [`Entry::hems`]: crate::scene::entry::Entry::hems
    fn on_hem(&self, curve: CurveId) -> bool {
        let hems = self.entry.iter().flat_map(|e| e.hems.into_iter().flatten());
        let sides = || {
            let seams = self.seam_table.seams.iter();
            let own = seams.filter(|s| CurveId(s.curve) == curve);
            own.flat_map(|s| s.sides).filter(|s| !s.twin)
        };
        let rings = &self.entry_ws.rings;
        let passes = |hem: u32, piece: u32, corner: usize| {
            let ring = rings.through(piece as usize, corner, RingPlace::default());
            ring == Some(hem as usize)
        };
        hems.into_iter().any(|hem| {
            sides().any(|s| {
                let count = self.slot_edges(s.piece).max(1);
                let edge = s.edge as usize;
                passes(hem, s.piece, edge) || passes(hem, s.piece, (edge + 1) % count)
            })
        })
    }

    /// How many edges the piece with index `k` in the seam table has.
    fn slot_edges(&self, k: u32) -> usize {
        let slot = self.seam_slot.get(k as usize);
        let slot = slot.and_then(|&s| self.slots.get(s as usize));
        slot.map_or(0, |s| s.fin.opened.edges.len())
    }

    /// The openings `parts` of the check "can it be put on?" as zips ([`remedy_zip`]); `None` if
    /// a line of them takes none, or none is on `curve`.
    pub(crate) fn remedy_zip(
        &mut self,
        curve: CurveId,
        parts: [[Option<RemedyPart>; MAX_PARTS]; 2],
        doc: &Closures,
        cutting: Cutting<'_>,
    ) -> Option<RemedyZip> {
        let piece = closure_pieces(&self.slots, &self.seam_slot, cutting.copies);
        remedy_zip(
            curve,
            parts,
            doc,
            &self.seam_table,
            cutting.mirror,
            &piece,
            &mut self.closure_ws,
            (&mut self.zips.trial, &mut self.zips.trial_set),
        )
    }

    /// The piece with index `k` in the seam table.
    pub(crate) fn seam_piece(&self, k: u32) -> Option<PieceId> {
        let slot = *self.seam_slot.get(k as usize)?;
        Some(self.slots.get(slot as usize)?.id)
    }

    /// The position on `track`, mm, of the point `at` of the table, for a slider on `piece`:
    /// that of the nearest point of the edges of the piece along the track. Past the ends of
    /// those edges it goes on straight, so a slider dragged beyond the waist of a bodice
    /// goes down the skirt, which is another piece elsewhere on the table. `None` if no edge
    /// of the piece is along the track.
    pub(crate) fn along_track(&self, track: &Track, piece: PieceId, at: DVec2) -> Option<f64> {
        let i = self.slots.iter().position(|s| s.id == piece)?;
        let k = *self.slot_seam.get(i)?;
        let outline = &self.slots[i].fin.opened;
        let at = at - self.at.get(i).copied()?;
        let own = || track.edges.iter().filter(move |e| e.piece == k);
        let low = own().fold(f64::MAX, |m, e| m.min(e.chain_mm[0]).min(e.chain_mm[1]));
        let high = own().fold(f64::MIN, |m, e| m.max(e.chain_mm[0]).max(e.chain_mm[1]));
        let is_end = |x: f64| x <= low || x >= high;
        let mut best: Option<(f64, f64)> = None;
        for e in own() {
            let open = e.chain_mm.map(is_end);
            if let Some((off, x)) =
                nearest_on_edge(outline.edge_points(e.edge as usize), e.chain_mm, open, at)
                && best.is_none_or(|(b, _)| off < b)
            {
                best = Some((off, x));
            }
        }
        best.map(|(_, x)| x)
    }
}

/// How far `at` is from an edge drawn by `points`, mm, and the position there, `ends` being
/// those of its first and last point; an `open` end goes on straight.
fn nearest_on_edge(
    points: &[DVec2],
    ends: [f64; 2],
    open: [bool; 2],
    at: DVec2,
) -> Option<(f64, f64)> {
    let length: f64 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
    if length <= 0.0 {
        return None;
    }
    let mut best: Option<(f64, f64)> = None;
    let mut walked = 0.0;
    let last = points.len() - 2;
    for (i, w) in points.windows(2).enumerate() {
        let span = w[1] - w[0];
        let len = span.length();
        if len <= 0.0 {
            continue;
        }
        let lo = if i == 0 && open[0] { f64::MIN } else { 0.0 };
        let hi = if i == last && open[1] { f64::MAX } else { len };
        let along = ((at - w[0]).dot(span) / len).clamp(lo, hi);
        let off = (w[0] + span * (along / len)).distance(at);
        if best.is_none_or(|(b, _)| off < b) {
            best = Some((off, walked + along));
        }
        walked += len;
    }
    let (off, x) = best?;
    // Millimetres past an end are millimetres of the next seam, whatever the share.
    let inside = x.clamp(0.0, length);
    let way = (ends[1] - ends[0]).signum();
    Some((
        off,
        ends[0] + (ends[1] - ends[0]) * inside / length + way * (x - inside),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_past_an_open_end_goes_on() {
        let points = [0.0, 50.0, 100.0].map(|y| DVec2::new(0.0, y));
        let read = |ends, open, y| {
            nearest_on_edge(&points, ends, open, DVec2::new(7.0, y)).expect("on it")
        };
        // Down the chain: a tenth longer on the chain than on this side.
        assert_eq!(read([200.0, 310.0], [false, true], 50.0), (7.0, 255.0));
        assert_eq!(read([200.0, 310.0], [false, true], 130.0), (7.0, 340.0));
        assert_eq!(read([200.0, 310.0], [false, true], -30.0).1, 200.0);
        // The other side of the seam runs up it.
        assert_eq!(read([310.0, 200.0], [true, false], -30.0), (7.0, 340.0));
    }
}
