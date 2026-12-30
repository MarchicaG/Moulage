//! The sizes whose pieces start at another edge than those of the largest.
//!
//! Where the outline of a piece starts is a matter of the mesh ([`mou_pattern::turn`]), so two sizes
//! of one garment may have the same ring of edges with other numbers: a sleeve whose end moved up is
//! cut from the hem on at one size and from a side of it at the next. Such a size is turned to the
//! numbers of the largest before it is compared and drawn, and from then on an index says the same
//! edge in both. A size that has them already is not touched.
//!
//! An edge is known by its line and by the seam it is a side of, never by its shape. A ring that comes
//! back to itself in more than one way is told by the order of its edges along their lines; if that
//! does not tell it either the size stays as it is, and does not nest.

use std::borrow::Cow;

use mou_io::pdf::CentreOn;
use mou_pattern::piece::RimKind;
use mou_pattern::seams::SeamKind;
use mou_pattern::turn::Turns;

use super::{SizePrint, other_laps, same_seams};

/// The sizes `layers`, those that need it turned to the numbers of the first.
pub(super) fn aligned<'a>(layers: &[(u32, &'a SizePrint)]) -> Vec<(u32, Cow<'a, SizePrint>)> {
    let Some(&(_, main)) = layers.first() else {
        return Vec::new();
    };
    let one = |&(size, print): &(u32, &'a SizePrint)| {
        let same = same_seams(&main.seams, &print.seams) && other_laps(main, print).is_none();
        let turns = if same { None } else { turns(main, print) };
        let print = match turns {
            Some(turns) => {
                let mut own = print.clone();
                own.turn(&turns);
                Cow::Owned(own)
            }
            None => Cow::Borrowed(print),
        };
        (size, print)
    };
    layers.iter().map(one).collect()
}

/// What an edge is, whatever its number: its line, what is beyond it, and the seams it is a side of,
/// as `(letter, kind, which sides)`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct EdgeName {
    curve: u32,
    kind: u8,
    seam: Option<(u32, SeamKind, u8)>,
}

/// The names of the edges of every piece, and the place of each among those of its line.
fn names(print: &SizePrint) -> Vec<Vec<(EdgeName, usize)>> {
    let all = print.pieces.iter().flat_map(|p| &p.piece.edges);
    let mut arcs: Vec<(u32, u32)> = all.map(|e| (e.curve, e.arc)).collect();
    arcs.sort_unstable();
    arcs.dedup();
    let place = |curve, arc| {
        let line = arcs.partition_point(|a| a.0 < curve);
        arcs.partition_point(|&a| a < (curve, arc)) - line
    };
    let mut out: Vec<Vec<_>> = Vec::new();
    for copy in &print.pieces {
        let edges = copy.piece.edges.iter().map(|e| {
            let name = EdgeName {
                curve: e.curve,
                kind: match e.kind {
                    RimKind::Free => 0,
                    RimKind::Dart => 1,
                    RimKind::Seam { .. } => 2,
                },
                seam: None,
            };
            (name, place(e.curve, e.arc))
        });
        out.push(edges.collect());
    }
    for seam in &print.seams.seams {
        for (bit, side) in [1, 2].into_iter().zip(&seam.sides) {
            let edges = out.get_mut(side.piece as usize);
            if let Some((name, _)) = edges.and_then(|p| p.get_mut(side.edge as usize)) {
                let sides = name.seam.map_or(0, |s| s.2) | bit;
                name.seam = Some((seam.label, seam.kind, sides));
            }
        }
    }
    out
}

/// From which edge each piece of `print` has the ring of that of `main`; `None` if they are not the
/// same pieces, or one has another ring.
fn turns(main: &SizePrint, print: &SizePrint) -> Option<Turns> {
    let ids = |p: &SizePrint| p.pieces.iter().map(|p| p.id).collect::<Vec<_>>();
    if ids(main) != ids(print) {
        return None;
    }
    let (want, own) = (names(main), names(print));
    let each = want.iter().zip(&own).map(|(want, own)| {
        let first = turn_of(want, own)?;
        Some([first, own.len()].map(|n| u32::try_from(n).unwrap_or(u32::MAX)))
    });
    Some(Turns::new(each.collect::<Option<Vec<_>>>()?)).filter(|t| !t.none())
}

/// The edge of `own` that is the first of `want`.
fn turn_of(want: &[(EdgeName, usize)], own: &[(EdgeName, usize)]) -> Option<usize> {
    if want.len() != own.len() {
        return None;
    }
    let ring = |first: usize| own[first..].iter().chain(&own[..first]);
    let named = |&first: &usize| ring(first).zip(want).all(|(a, b)| a.0 == b.0);
    let placed = |&first: &usize| ring(first).zip(want).all(|(a, b)| a == b);
    let found: Vec<usize> = (0..own.len()).filter(named).collect();
    match found[..] {
        [first] => Some(first),
        [] => None,
        _ => {
            let mut told = found.into_iter().filter(placed);
            told.next().filter(|_| told.next().is_none())
        }
    }
}

impl SizePrint {
    /// Turns its pieces, and all that names an edge of them.
    fn turn(&mut self, turns: &Turns) {
        // All of it, so that what is added to a size is looked at here too.
        let Self {
            block: _,
            notes: _,
            pieces,
            seams,
            hem: _,
            middles,
            openings: _,
            closures,
            slits,
            bands,
            facings,
            pockets,
            // Pieces of their own.
            bags: _,
            laps,
            flies,
            collars,
            flounces,
            entry,
        } = self;
        for (k, copy) in (0..).zip(&mut *pieces) {
            copy.piece.turn(turns.first(k));
            copy.cut.turn(k, turns);
            turns.list(k, &mut copy.centre);
            turns.list(k, &mut copy.gather);
        }
        seams.turn(turns, |piece, first, count| {
            let marks = pieces.get_mut(piece).map(|p| &mut p.marks);
            // After the notches of the seams come those of what is sewn on.
            let own = marks.into_iter().flatten();
            for mark in own.filter(|m| (m.notch as usize) < count) {
                let old = mark.notch as usize;
                mark.notch = u32::try_from((old + count - first) % count).unwrap_or(mark.notch);
            }
        });
        for copy in pieces {
            copy.marks.sort_by_key(|m| m.notch);
        }
        for mark in middles {
            if let CentreOn::Edge(edge) = &mut mark.on {
                turns.set(mark.piece, edge);
            }
        }
        closures.turn(turns);
        slits.turn(turns);
        bands.turn(turns);
        facings.turn(turns);
        pockets.turn(turns);
        laps.turn(turns);
        flies.turn(turns);
        collars.turn(turns);
        flounces.turn(turns);
        let borders = entry.iter_mut().flat_map(|e| e.finish.iter_mut().flatten());
        for [piece, edge] in borders.flat_map(|b| b.centres.iter_mut().flatten()) {
            turns.set(*piece, edge);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edge(curve: u32, seam: Option<u32>, place: usize) -> (EdgeName, usize) {
        let seam = seam.map(|s| (s, SeamKind::Join, 1));
        let kind = 2;
        (EdgeName { curve, kind, seam }, place)
    }

    #[test]
    fn the_ring_is_told_by_its_lines() {
        let ring = [
            edge(1, Some(0), 0),
            edge(2, Some(1), 0),
            edge(3, None, 0),
            edge(2, Some(2), 1),
        ];
        for first in 0..4 {
            let mut own = ring;
            own.rotate_right(first);
            assert_eq!(turn_of(&ring, &own), Some(first));
        }
        // Never a mirror.
        let mut mirror = ring;
        mirror.reverse();
        assert_eq!(turn_of(&ring, &mirror), None);
        assert_eq!(turn_of(&ring, &ring[..3]), None);
    }

    #[test]
    fn an_ambiguous_ring_is_told_by_the_order_along_its_lines() {
        let ring = [0, 1, 2].map(|place| edge(4, None, place));
        let mut own = ring;
        own.rotate_right(2);
        assert_eq!(turn_of(&ring, &own), Some(2));
        // Nothing tells one from the other: not guessed.
        let ring = [0; 3].map(|place| edge(4, None, place));
        assert_eq!(turn_of(&ring, &ring), None);
    }
}
