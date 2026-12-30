//! The closures of the document on the pattern (M8-T09, D163): for every line with a zip, the
//! stretch of its seams that stays open, on every piece that carries them.
//!
//! [`resolve`] reads the closures of the document ([`Closures`]), the seam table and the pieces
//! as printed, and writes a [`ClosureSet`]. It is derived data: never in the file.
//!
//! # The chain
//!
//! A closure belongs to a line, and a line can be sewn in many stretches: a dart that arrives
//! at a side divides it, a waist cuts a side in two. The seams along the line, linked where one
//! ends and the next starts (the same vertex of the cut), are its **chain**, walked from the
//! end the closure starts from. Where the line is not sewn all along, the chain is the first
//! sewn run from that end. A position on it is a distance from there, mm, along the seam as
//! printed (the mean of the two sides, which differ by hundredths); on each side it is the
//! same fraction of the edge, as the notches are.
//!
//! - A line with no seam (taken off, no longer sewn, a centre with the mirror off or on the
//!   fold) has no chain, and the closure opens nothing. Where a piece still has an edge along it,
//!   and the user looks for it, the view says so ([`ClosureProblem::Unsewn`]); else it is left out.
//! - The two ends of a **closed** line are one point: `start` goes round it as it was drawn and
//!   `end` against it, both from the first junction at or after its first node (from that node
//!   without any). A closure as long as the line opens it all round.
//! - The ends of a line are its first and its last node; for the centres `start` is the top.
//!
//! # What stays open
//!
//! From the end of the chain, as long as the document asks; the whole chain without a length,
//! or if it is shorter than that ([`ClosureNote::Short`]: a note, nothing is refused; not for
//! less than [`CLOSURE_SHORT_MM`]). An end
//! of the opening is **open** if it is on the free border of the garment, or where another
//! closure goes on (a side below the waist, drawn as another line). Any other end is a
//! **stop**: the sewing starts there. A stop is at least [`CLOSURE_CLEAR_MM`] from the crotch
//! and from any other seam that arrives at the chain: at the ends of the chain the opening is
//! shorter, between two stretches it moves back towards its start
//! or on, if there is no room behind ([`ClosureNote::Moved`], if a length was asked). Nor is
//! a scrap of seam shorter than that left between a stop and the end of the chain, which no
//! machine sews: if the end is on the free border the opening runs on to it, otherwise it is
//! shorter ([`ClosureNote::Moved`] both ways). The length to buy is that of the opening.
//!
//! No zip goes into a gathered seam, into a seam that has one already, or where the rule above
//! leaves no room: [`ClosureProblem`], and the pattern is as without that closure. One that is
//! refused does not keep another off its seams.
//!
//! # When it is put in
//!
//! After every seam it touches ([`ClosureSet::touched`]): those it is in, and those with an end
//! on the stretch that stays open, its ends included, as a waist the zip of a side runs over.
//!
//! # For the check "can it be put on?" (`docs/plans/M8.md`, T04)
//!
//! [`SeamClosure::reaches`] says which ends open a free border: an opening that reaches one
//! takes the limit off the sections it crosses. The length to propose is set by a command
//! (`Edit::SetClosure`), so nothing here needs to know it.
//!
//! Nothing is allocated once the buffers have grown.

mod level;
pub mod pockets;
pub mod slits;
pub mod track;

use std::ops::Range;

use glam::{DVec2, DVec3, Vec3A};
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::piece::{PieceMesh, RimKind};
use mou_pattern::seams::{SeamKind, SeamSide, SeamTable};
use mou_pattern::sheet::{CentreSide, PrintCentre};
use mou_pattern::turn::Turns;

use crate::closures::{CLOSURE_STEP_MM, Closure, ClosureFrom, Closures};
use crate::lines::CurveId;
use crate::update::{ClosureEnd, ClosureLevel, ClosureNote, ClosurePlace, ClosureProblem};

/// The margin of the seams of a line with a closure, both sides, unless the user chose one, mm:
/// what a zip is sewn to.
pub const CLOSURE_ALLOWANCE_MM: f64 = 15.0;

/// A stop is at least this far from the crotch and from any other seam, mm.
pub const CLOSURE_CLEAR_MM: f64 = 20.0;

/// An opening shorter than the zip asked by less than this, mm, is as long as it: no tape
/// and no machine tells them apart. There is no note, and the zip keeps its length in writing
/// ([`SeamClosure::label_cm`]).
pub const CLOSURE_SHORT_MM: f64 = 1.0;

/// Two positions on a chain closer than this are the same, mm.
const SAME_MM: f64 = 1e-6;

/// A piece of the seam table, as [`resolve`] reads it.
#[derive(Clone, Copy)]
pub struct ClosurePiece<'a> {
    pub mesh: &'a PieceMesh,
    /// The outline as printed, hems and openings included.
    pub outline: &'a PatternPiece,
    /// What its edges on the centre are, one per edge, or empty.
    pub centre: &'a [Option<PrintCentre>],
    /// Per edge, the buttons of its centre, mm across, 0 without (M8); or empty.
    pub buttons: &'a [u8],
    /// Its vertices on the body.
    pub pos: &'a [DVec3],
    /// Cut twice, the second mirrored.
    pub pair: bool,
}

/// A closure of the document on the pattern. See the [module docs](self).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeamClosure {
    pub curve: CurveId,
    /// What the document asks.
    pub asked: Closure,
    /// Why there is no zip: the pattern is then as without this closure, and the lengths
    /// below but `seam_mm` are 0.
    pub problem: Option<ClosureProblem>,
    pub note: Option<ClosureNote>,
    pub place: ClosurePlace,
    /// Length of the chain, mm.
    pub seam_mm: f64,
    /// Where the opening starts and ends on the chain, mm from the end the closure starts from.
    pub span: [f64; 2],
    /// Whether each end of the opening is open: on the free border, or going on into another
    /// closure. The others are stops.
    pub reaches: [bool; 2],
    /// The first of the closures it goes on into, itself included: they are one zip.
    pub group: u32,
    /// Length of the zip, mm: of the opening with those of its group, one within
    /// [`CLOSURE_SHORT_MM`] of what was asked counted as asked.
    pub total_mm: f64,
    /// It ends where another closure of its group starts: the slider is on that one.
    pub leads_on: bool,
    /// How straight down the body the chain runs, from its start to its end: 1 plumb, 0 level
    /// (or round to where it started), below 0 if it runs up.
    pub fall: f64,
}

impl SeamClosure {
    /// The closure `asked` on the buttoned centre `curve`: refused, whatever its chain is.
    /// One that is nowhere on the pattern, and why.
    fn refused(
        curve: CurveId,
        asked: Closure,
        (problem, place): (ClosureProblem, ClosurePlace),
        group: u32,
    ) -> Self {
        Self {
            curve,
            asked,
            problem: Some(problem),
            note: None,
            place,
            seam_mm: 0.0,
            span: [0.0; 2],
            reaches: [false; 2],
            group,
            total_mm: 0.0,
            leads_on: false,
            fall: 0.0,
        }
    }

    /// How long the opening is, mm.
    pub fn open_mm(&self) -> f64 {
        self.span[1] - self.span[0]
    }

    /// How much of the zip is in the opening, mm: what was asked, if the opening is as long
    /// ([`CLOSURE_SHORT_MM`]).
    fn zip_mm(&self) -> f64 {
        let open = self.open_mm();
        let same = |mm: &f64| (0.0..CLOSURE_SHORT_MM).contains(&(mm - open));
        self.asked.mm.filter(same).unwrap_or(open)
    }

    /// The length that is written, whole centimetres: that of the zip to buy, never longer
    /// than the opening by [`CLOSURE_SHORT_MM`]. For the pieces, the cover and the table alike.
    pub fn label_cm(&self) -> u32 {
        let cm = ((self.total_mm + 0.01) / CLOSURE_STEP_MM).floor().max(1.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "whole, from 1 up; a garment is metres at most"
        )]
        let cm = cm as u32;
        cm
    }
}

/// An edge of a piece along the chain of a closure that holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClosureEdge {
    /// Index into [`ClosureSet::closures`].
    pub closure: u32,
    /// The seam: index into `SeamTable::seams`, its label.
    pub seam: u32,
    /// Index of the piece in the seam table, and of its edge.
    pub piece: u32,
    pub edge: u32,
    /// Its margin, mm: of the document, not of the chain, so [`resolve`] leaves 0 and the table
    /// writes it.
    pub margin_mm: f64,
    /// Where the first and the last point of the edge, in the order of the outline, are on
    /// the chain, mm: a point of the edge is between them in proportion.
    pub chain_mm: [f64; 2],
    /// The part that stays open, mm along the printed edge from its first point, increasing;
    /// `None` if it is sewn whole.
    pub open_mm: Option<[f64; 2]>,
}

/// An end of the opening of a closure, on one piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClosureMark {
    pub closure: u32,
    pub piece: u32,
    pub edge: u32,
    pub end: ClosureEnd,
    /// The sewing starts there: a circle on the seam line.
    pub stop: bool,
    /// The slider of the zip is there: what is dragged for its length (M8-T10).
    pub slider: bool,
    /// On the seam line, in the frame of the piece.
    pub at: DVec2,
    /// The unit direction of the seam line there, in the order of the outline.
    pub along: DVec2,
}

/// The closures of a document on its pattern.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClosureSet {
    /// By increasing line, orphans left out.
    pub closures: Vec<SeamClosure>,
    /// For each of them, which of the zips at its place it is, or empty (the slits): see
    /// `level.rs`.
    pub levels: Vec<Option<ClosureLevel>>,
    /// The edges of the chains of those without a problem, closure after closure, each chain
    /// from the end it starts from.
    pub edges: Vec<ClosureEdge>,
    /// Both ends of every opening, on every piece that has them.
    pub marks: Vec<ClosureMark>,
    /// See [`ClosureSet::touched`]: `[closure, seam]`, sorted.
    touching: Vec<[u32; 2]>,
    /// See [`ClosureSet::chosen`].
    chosen: bool,
}

/// The edges and the marks of closures, or of pockets, on the pieces turned.
fn turn_edges(edges: &mut [ClosureEdge], marks: &mut [ClosureMark], turns: &Turns) {
    for edge in edges {
        turns.set(edge.piece, &mut edge.edge);
    }
    for mark in marks {
        turns.set(mark.piece, &mut mark.edge);
    }
}

impl ClosureSet {
    /// The same on the pieces turned: see `scene::nest`.
    pub(super) fn turn(&mut self, turns: &Turns) {
        turn_edges(&mut self.edges, &mut self.marks, turns);
    }

    pub fn clear(&mut self) {
        self.closures.clear();
        self.levels.clear();
        self.edges.clear();
        self.marks.clear();
        self.touching.clear();
        self.chosen = false;
    }

    /// The user chose where the garment opens: a closure holds, or is on a seam of a piece
    /// still being flattened. The automatic opening (D116) is then not looked for.
    pub fn chosen(&self) -> bool {
        self.chosen
    }

    /// The edges of closure `closure`, in the order of its chain.
    pub fn edges_of(&self, closure: u32) -> impl Iterator<Item = &ClosureEdge> + '_ {
        self.edges.iter().filter(move |e| e.closure == closure)
    }

    /// The seams a zip, the closures of `group`, is in, and those with an end on the stretch it
    /// leaves open: it is put in after all of them. A seam may come more than once.
    pub fn touched(&self, group: u32) -> impl Iterator<Item = u32> + '_ {
        self.touching.iter().filter_map(move |&[closure, seam]| {
            let of = self.closures.get(closure as usize)?;
            (of.group == group).then_some(seam)
        })
    }

    /// The first closure that runs down a centre from the free border at its top, the one the
    /// words of the automatic opening (D116) can say.
    pub(super) fn down_a_centre(&self) -> Option<(u32, &SeamClosure)> {
        (0..).zip(&self.closures).find(|(_, c)| {
            c.problem.is_none()
                && c.fall >= 0.0
                && c.reaches[0]
                && matches!(
                    c.place,
                    ClosurePlace::CentreFront | ClosurePlace::CentreBack
                )
        })
    }
}

/// A seam of a chain, walked from the end the closure starts from.
#[derive(Clone, Copy, Debug)]
struct Link {
    seam: u32,
    /// The points of the garment it starts and ends at ([`point_of`]).
    ends: [u32; 2],
    /// Where the two are on the body, mm.
    spots: [DVec3; 2],
    /// Its place along the line; stretches of one arc have the same.
    order: i64,
    /// Whether the outline of each side runs as the chain does.
    with: [bool; 2],
    /// Where it starts and ends on the chain, mm.
    at: [f64; 2],
}

/// The buffers of [`resolve`].
#[derive(Default)]
pub struct ClosureWork {
    /// Vertices of the cut that are one point once the darts drawn as a V are sewn: the
    /// second is the first.
    joined: Vec<[u32; 2]>,
    /// The points of the free border, sorted.
    border: Vec<u32>,
    /// The ends of every seam, `[point, seam]`.
    ends: Vec<[u32; 2]>,
    /// The seams of the line being read.
    links: Vec<Link>,
    /// The chains, one after the other, and that of each closure of the set.
    chains: Vec<Link>,
    ranges: Vec<Range<usize>>,
    /// The seams that arrive at the chain being measured, mm along it.
    stops: Vec<f64>,
    /// The chain of a pocket on the body, and how far along it every point is, mm.
    path: (Vec<Vec3A>, Vec<f64>),
}

/// Point of the garment of vertex `v` of the cut.
fn point_of(joined: &[[u32; 2]], mut v: u32) -> u32 {
    // Each step goes to a smaller vertex.
    while let Some(j) = joined.iter().find(|j| j[1] == v) {
        v = j[0];
    }
    v
}

/// The vertices of the piece at the two ends of rim arc `edge`, in the order of the rim.
pub(super) fn ends_of(mesh: &PieceMesh, edge: u32) -> Option<[u32; 2]> {
    let arc = mesh.rim_arcs.get(edge as usize)?;
    let at = |k: u32| mesh.rim.get(k as usize % mesh.rim.len().max(1)).copied();
    Some([at(arc.rim.start)?, at(arc.rim.end)?])
}

/// Whether the rim of the piece runs against `curve` along `edge`, and whether `curve` runs
/// there as the line the arc is numbered along; `None` if it does not run there.
pub(super) fn runs_along(mesh: &PieceMesh, edge: u32, curve: u32) -> Option<(bool, bool)> {
    let arc = mesh.rim_arcs.get(edge as usize)?;
    if arc.curve == curve {
        return Some((arc.reversed, true));
    }
    let sharers = arc.sharers.start as usize..arc.sharers.end as usize;
    let shared = mesh.sharers.get(sharers)?;
    let own = shared.iter().find(|s| s.curve == curve)?;
    Some((own.reversed, own.reversed == arc.reversed))
}

/// The point `mm` along edge `edge` of `outline` from its first point, and the unit direction
/// of the outline there.
pub(super) fn along_edge(outline: &PatternPiece, edge: u32, mm: f64) -> Option<(DVec2, DVec2)> {
    let line = &outline.edges.get(edge as usize)?.line;
    let points = outline
        .points
        .get(line.start as usize..line.end as usize)
        .unwrap_or(&[]);
    let mut left = mm.max(0.0);
    let mut last = None;
    for w in points.windows(2) {
        let len = w[0].distance(w[1]);
        if len <= 0.0 {
            continue;
        }
        let dir = (w[1] - w[0]) / len;
        if left <= len {
            return Some((w[0] + dir * left, dir));
        }
        left -= len;
        last = Some((w[1], dir));
    }
    // Past the end by a rounding.
    last
}

impl ClosureWork {
    /// Reads the ends of every seam and of every free edge.
    fn read_ends<'a>(
        &mut self,
        table: &SeamTable,
        piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
    ) {
        self.joined.clear();
        self.border.clear();
        self.ends.clear();
        let vertices = |side: &SeamSide| {
            let mesh = piece(side.piece)?.mesh;
            let ends = ends_of(mesh, side.edge)?;
            let source = |v: u32| mesh.source.get(v as usize).copied();
            Some([source(ends[0])?, source(ends[1])?])
        };
        // The legs of a V are two lines of the body, one point at the mouth once sewn; the lips
        // of an inner cut are the same vertices already.
        for seam in table.seams.iter().filter(|s| s.kind == SeamKind::Dart) {
            let [Some(a), Some(b)] = [vertices(&seam.sides[0]), vertices(&seam.sides[1])] else {
                continue;
            };
            for (x, y) in [(a[0], b[1]), (a[1], b[0])] {
                let (x, y) = (point_of(&self.joined, x), point_of(&self.joined, y));
                if x != y {
                    self.joined.push([x.min(y), x.max(y)]);
                }
            }
        }
        for (s, seam) in (0..).zip(&table.seams) {
            for side in seam.sides.iter().filter(|side| !side.twin) {
                for v in vertices(side).into_iter().flatten() {
                    self.ends.push([point_of(&self.joined, v), s]);
                }
            }
        }
        for k in 0.. {
            let Some(of) = piece(k) else { break };
            for (e, arc) in (0..).zip(&of.mesh.rim_arcs) {
                let fold = of
                    .centre
                    .get(e as usize)
                    .is_some_and(|c| c.is_some_and(|c| c.kind == CentreKind::Fold));
                if fold
                    || arc.kind == RimKind::Dart
                    || table.seam_of(k as usize, e as usize).is_some()
                {
                    continue;
                }
                for v in ends_of(of.mesh, e).into_iter().flatten() {
                    if let Some(&v) = of.mesh.source.get(v as usize) {
                        self.border.push(point_of(&self.joined, v));
                    }
                }
            }
        }
        self.border.sort_unstable();
    }

    /// The chain of the closure of `curve` from `from`, appended to `chains`; `None` if the
    /// line is not sewn.
    fn chain<'a>(
        &mut self,
        curve: CurveId,
        from: ClosureFrom,
        table: &SeamTable,
        piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
    ) -> Option<Range<usize>> {
        // The centre back is cut from the crotch up; its start is the top.
        let against = (from == ClosureFrom::End) != (curve == CurveId::CENTRE_BACK);
        self.links.clear();
        for (s, seam) in (0..).zip(&table.seams) {
            if seam.kind != SeamKind::Join {
                continue;
            }
            let along = |side: &SeamSide| runs_along(piece(side.piece)?.mesh, side.edge, curve.0);
            let [Some((reversed, forward)), Some((other, _))] =
                [along(&seam.sides[0]), along(&seam.sides[1])]
            else {
                continue;
            };
            let read = || {
                let of = piece(seam.sides[0].piece)?;
                let mut v = ends_of(of.mesh, seam.sides[0].edge)?;
                if reversed != against {
                    v.reverse();
                }
                let point = |v: u32| of.mesh.source.get(v as usize).copied();
                let spot = |v: u32| of.pos.get(v as usize).copied();
                Some(([point(v[0])?, point(v[1])?], [spot(v[0])?, spot(v[1])?]))
            };
            let Some((ends, spots)) = read() else {
                continue;
            };
            self.links.push(Link {
                seam: s,
                ends: ends.map(|v| point_of(&self.joined, v)),
                spots,
                order: if forward == against {
                    -i64::from(seam.arc)
                } else {
                    i64::from(seam.arc)
                },
                with: [reversed == against, other == against],
                at: [0.0; 2],
            });
        }
        let links = &mut self.links;
        // The first stretch: nothing of the line arrives at it. On a closed line something
        // always does.
        let first = (0..links.len())
            .filter(|&i| links.iter().all(|l| l.ends[1] != links[i].ends[0]))
            .min_by_key(|&i| links[i].order)
            .or_else(|| (0..links.len()).min_by_key(|&i| links[i].order))?;
        let start = self.chains.len();
        let mut link = links.swap_remove(first);
        let mut walked = 0.0;
        loop {
            let len = table.seams[link.seam as usize].len_mm;
            let end = walked + f64::midpoint(len[0], len[1]);
            link.at = [walked, end];
            walked = end;
            self.chains.push(link);
            let next = (0..links.len())
                .filter(|&i| links[i].ends[0] == link.ends[1])
                .min_by_key(|&i| (links[i].order < link.order, links[i].order));
            match next {
                Some(i) => link = links.swap_remove(i),
                None => break,
            }
        }
        Some(start..self.chains.len())
    }

    /// Whether a seam that is not of `chain` arrives at `point`.
    fn crossed(&self, chain: &[Link], point: u32) -> bool {
        self.ends
            .iter()
            .any(|&[p, seam]| p == point && chain.iter().all(|l| l.seam != seam))
    }

    /// The opening of closure `i` of `set`: its span, its ends and its note, or that there is
    /// no room for it. See "What stays open" in the [module docs](self).
    fn open(&mut self, set: &mut ClosureSet, i: usize) {
        let mut stops = std::mem::take(&mut self.stops);
        let chain = &self.chains[self.ranges[i].clone()];
        let length = set.closures[i].seam_mm;
        let asked = set.closures[i].asked.mm;
        let ends = [chain[0].ends[0], chain[chain.len() - 1].ends[1]];
        let open = ends.map(|p| {
            self.border.binary_search(&p).is_ok() || self.goes_on(&set.closures, i, p, ends)
        });
        // Another seam at an end keeps a stop away from it also where the opening can go on:
        // just under the waist, in a zip that comes down from above it (M8-T10).
        let crossed = ends.map(|p| self.crossed(chain, p));
        let blocked = [0, 1].map(|k| !open[k] && crossed[k]);
        // On the free border there is always the choice to open the seam to its end.
        let free = open[1] && self.border.binary_search(&ends[1]).is_ok();

        stops.clear();
        if crossed[0] {
            stops.push(0.0);
        }
        for pair in chain.windows(2) {
            if self.crossed(chain, pair[0].ends[1]) {
                stops.push(pair[0].at[1]);
            }
        }
        if crossed[1] {
            stops.push(length);
        }
        let near = |x: f64, s: f64| (x - s).abs() < CLOSURE_CLEAR_MM - SAME_MM;
        let up = |mut x: f64| {
            for &s in &stops {
                if near(x, s) {
                    x = s + CLOSURE_CLEAR_MM;
                }
            }
            x
        };
        let from = if open[0] { 0.0 } else { up(0.0) };
        let last = if blocked[1] {
            length - CLOSURE_CLEAR_MM
        } else {
            length
        };
        // Held to the seam before any sum: a file can ask for 1e308 mm.
        let most = (last - from).max(0.0);
        let want = asked.map_or(most, |mm| mm.min(most));
        // Less than the shortest zip is no opening, unless a file asks for less.
        let shortest = asked.map_or(CLOSURE_STEP_MM, |mm| mm.min(CLOSURE_STEP_MM));
        let to_end = |x: f64| x >= length - SAME_MM || free && near(x, length);
        let mut to = from + want;
        let mut whole = open[1] && to_end(to);
        if !whole {
            // The end of the chain is as another seam for what is left before it.
            if !crossed[1] && to < length - SAME_MM && near(to, length) {
                to = length - CLOSURE_CLEAR_MM;
            }
            for &s in stops.iter().rev() {
                if near(to, s) {
                    to = s - CLOSURE_CLEAR_MM;
                }
            }
            if to - from < shortest - SAME_MM {
                to = up(from + want);
                whole = open[1] && to_end(to);
                if !whole && to < length - SAME_MM && near(to, length) {
                    // Neither behind nor ahead.
                    to = from;
                }
            }
        }
        if whole {
            to = length;
        }
        let c = &mut set.closures[i];
        if to - from < shortest - SAME_MM || to - from <= SAME_MM || to > last + SAME_MM {
            c.problem = Some(ClosureProblem::NoRoom);
        } else {
            c.span = [from, to];
            c.reaches = [open[0], whole];
            c.note = if asked.is_some_and(|mm| mm - most >= CLOSURE_SHORT_MM) {
                Some(ClosureNote::Short)
            } else if asked.is_some()
                && !(-SAME_MM..CLOSURE_SHORT_MM).contains(&(want - (to - from)))
            {
                Some(ClosureNote::Moved)
            } else {
                None
            };
        }
        self.stops = stops;
    }

    /// One zip on a seam: of the closures that share one, the first that has not been refused.
    fn share_seams(&self, closures: &mut [SeamClosure]) {
        let chain = |i: usize| &self.chains[self.ranges[i].clone()];
        let refused = |c: &SeamClosure| {
            matches!(
                c.problem,
                Some(
                    ClosureProblem::NoRoom
                        | ClosureProblem::Gathered
                        | ClosureProblem::NotAtHem
                        | ClosureProblem::Buttons
                        | ClosureProblem::Unsewn
                )
            )
        };
        for i in 0..closures.len() {
            if refused(&closures[i]) {
                continue;
            }
            let shares = |j: usize| {
                let mut own = chain(i).iter();
                own.any(|a| chain(j).iter().any(|b| a.seam == b.seam))
            };
            let taken = (0..i).any(|j| closures[j].problem.is_none() && shares(j));
            closures[i].problem = taken.then_some(ClosureProblem::Taken);
        }
    }

    /// The seams closure `i` of `set` touches ([`ClosureSet::touched`]).
    fn find_touching(&self, i: usize, set: &mut ClosureSet) {
        let c = set.closures[i];
        if c.problem.is_some() {
            return;
        }
        let from = set.touching.len();
        let closure = u32::try_from(i).unwrap_or(u32::MAX);
        let open = c.span[0] - SAME_MM..=c.span[1] + SAME_MM;
        for link in &self.chains[self.ranges[i].clone()] {
            if link.at[1].min(c.span[1]) - link.at[0].max(c.span[0]) > SAME_MM {
                set.touching.push([closure, link.seam]);
            }
            for (point, at) in link.ends.into_iter().zip(link.at) {
                if open.contains(&at) {
                    let here = self.ends.iter().filter(|e| e[0] == point);
                    set.touching.extend(here.map(|e| [closure, e[1]]));
                }
            }
        }
        set.touching[from..].sort_unstable();
        set.touching.dedup();
    }

    /// Whether another closure of `closures` (or `i` itself, all round a closed line) goes on
    /// from closure `i` at `point`, one of its `ends`.
    fn goes_on(&self, closures: &[SeamClosure], i: usize, point: u32, ends: [u32; 2]) -> bool {
        let reaches_end = |c: &SeamClosure| c.asked.mm.is_none_or(|mm| mm >= c.seam_mm - SAME_MM);
        closures.iter().enumerate().any(|(j, c)| {
            if c.problem.is_some() {
                return false;
            }
            if i == j {
                return ends[0] == ends[1] && reaches_end(c);
            }
            let other = &self.chains[self.ranges[j].clone()];
            other[0].ends[0] == point || other[other.len() - 1].ends[1] == point && reaches_end(c)
        })
    }

    /// Gives the closures that go on into each other one group and one length.
    fn group(&self, closures: &mut [SeamClosure]) {
        let touch = |a: &SeamClosure, i: usize, b: &SeamClosure, j: usize| {
            let ends = |c: &SeamClosure, k: usize| {
                let chain = &self.chains[self.ranges[k].clone()];
                [
                    c.reaches[0].then(|| chain[0].ends[0]),
                    c.reaches[1].then(|| chain[chain.len() - 1].ends[1]),
                ]
            };
            let (a, b) = (ends(a, i), ends(b, j));
            a.iter().flatten().any(|p| b.contains(&Some(*p)))
        };
        // A handful of closures: a pass for each link of the longest group.
        loop {
            let mut changed = false;
            for i in 0..closures.len() {
                for j in 0..closures.len() {
                    let (a, b) = (closures[i], closures[j]);
                    if a.problem.is_none()
                        && b.problem.is_none()
                        && b.group < a.group
                        && touch(&a, i, &b, j)
                    {
                        closures[i].group = b.group;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        for i in 0..closures.len() {
            let group = closures[i].group;
            closures[i].total_mm = closures
                .iter()
                .filter(|c| c.group == group && c.problem.is_none())
                .map(SeamClosure::zip_mm)
                .sum();
            let chain = |k: usize| &self.chains[self.ranges[k].clone()];
            // That of a buttoned centre is empty.
            let Some(end) = chain(i).last().map(|l| l.ends[1]) else {
                continue;
            };
            closures[i].leads_on = closures[i].reaches[1]
                && closures.iter().enumerate().any(|(j, c)| {
                    j != i && c.group == group && c.reaches[0] && chain(j)[0].ends[0] == end
                });
        }
    }
}

/// The closures `doc` on the pieces of `table`, `piece(k)` being the `k`-th (`None` past the
/// last), into `out`. With `mirror` the garment is drawn on its left half. See the
/// [module docs](self).
pub fn resolve<'a>(
    doc: &Closures,
    table: &SeamTable,
    mirror: bool,
    piece: impl Fn(u32) -> Option<ClosurePiece<'a>>,
    work: &mut ClosureWork,
    out: &mut ClosureSet,
) {
    out.clear();
    if doc.is_empty() {
        return;
    }
    let _span = tracing::trace_span!("closures").entered();
    work.read_ends(table, &piece);
    work.chains.clear();
    work.ranges.clear();
    for (curve, asked) in doc.iter() {
        let found = work.chain(curve, asked.from, table, &piece);
        if let Some(why) = keeps_out(curve, found.is_some(), &piece) {
            let group = u32::try_from(out.closures.len()).unwrap_or(u32::MAX);
            out.closures
                .push(SeamClosure::refused(curve, asked, why, group));
            let end = work.chains.len();
            work.ranges.push(found.unwrap_or(end..end));
            continue;
        }
        let Some(range) = found else {
            continue;
        };
        let chain = &work.chains[range.clone()];
        let (first, last) = (chain[0], chain[chain.len() - 1]);
        if !last.at[1].is_finite() {
            // A piece still to be flattened: nothing to say yet.
            out.chosen = true;
            work.chains.truncate(range.start);
            continue;
        }
        let asked_mm = asked.mm.unwrap_or(f64::INFINITY);
        let gathered = chain
            .iter()
            .any(|l| l.at[0] < asked_mm && table.seams[l.seam as usize].gather().is_some());
        out.closures.push(SeamClosure {
            curve,
            asked,
            problem: gathered.then_some(ClosureProblem::Gathered),
            note: None,
            place: place_of(
                &table.seams[first.seam as usize].sides,
                mirror,
                chain,
                &piece,
            ),
            seam_mm: last.at[1],
            span: [0.0; 2],
            reaches: [false; 2],
            group: u32::try_from(out.closures.len()).unwrap_or(u32::MAX),
            total_mm: 0.0,
            leads_on: false,
            fall: (first.spots[0] - last.spots[1]).normalize_or_zero().y,
        });
        work.ranges.push(range);
    }
    // A closure without room no longer goes on into its neighbours, nor takes its seams from
    // another: they are read again. Each turn refuses one more, or is the last.
    loop {
        let refused = |set: &ClosureSet| {
            let no_room = |c: &&SeamClosure| c.problem == Some(ClosureProblem::NoRoom);
            set.closures.iter().filter(no_room).count()
        };
        let before = refused(out);
        work.share_seams(&mut out.closures);
        for i in 0..out.closures.len() {
            if out.closures[i].problem.is_none() {
                work.open(out, i);
            }
        }
        if refused(out) == before {
            break;
        }
    }
    for c in out.closures.iter_mut().filter(|c| c.problem.is_some()) {
        // What an earlier turn gave it.
        (c.span, c.reaches, c.note) = ([0.0; 2], [false; 2], None);
    }
    work.group(&mut out.closures);
    work.find_levels(out);
    out.chosen |= out.closures.iter().any(|c| c.problem.is_none());
    for i in 0..out.closures.len() {
        write_edges(i, &work.chains[work.ranges[i].clone()], table, &piece, out);
        work.find_touching(i, out);
    }
}

/// The centre line `curve` is, if a piece has buttons along it (M8): it takes no zip and no slit,
/// also where the rest of it is sewn.
fn buttoned<'a>(
    curve: CurveId,
    piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
) -> Option<ClosurePlace> {
    for of in (0..).map_while(piece) {
        for (e, _) in (0..).zip(of.buttons).filter(|(_, mm)| **mm > 0) {
            if runs_along(of.mesh, e, curve.0).is_some() {
                let centre = of.centre.get(e as usize).copied().flatten();
                return Some(match centre.map(|c| c.side) {
                    Some(CentreSide::Front) => ClosurePlace::CentreFront,
                    _ => ClosurePlace::CentreBack,
                });
            }
        }
    }
    None
}

/// Whether an edge of a piece runs along the line or the centre `curve`.
fn drawn_on<'a>(curve: CurveId, piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>) -> bool {
    (0..).map_while(piece).any(|of| {
        let mut edges = 0..u32::try_from(of.outline.edges.len()).unwrap_or(0);
        edges.any(|e| runs_along(of.mesh, e, curve.0).is_some())
    })
}

/// Why nothing opens the line `curve`, `sewn` or not, before its seams are looked at, and where it is.
fn keeps_out<'a>(
    curve: CurveId,
    sewn: bool,
    piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
) -> Option<(ClosureProblem, ClosurePlace)> {
    if let Some(place) = buttoned(curve, piece) {
        return Some((ClosureProblem::Buttons, place));
    }
    let unsewn = !sewn && drawn_on(curve, piece);
    unsewn.then_some((ClosureProblem::Unsewn, ClosurePlace::Line))
}

/// Where the closure along `chain` is on the garment; `sides` are those of its first seam. Of a
/// pair the document has one side only, which with the mirror is the left: without it, the one
/// it is drawn on.
fn place_of<'a>(
    sides: &[SeamSide; 2],
    mirror: bool,
    chain: &[Link],
    piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
) -> ClosurePlace {
    let of = |side: &SeamSide| piece(side.piece);
    if sides.iter().any(|s| s.twin) {
        let side = &sides[0];
        let centre = of(side).and_then(|p| p.centre.get(side.edge as usize).copied().flatten());
        return match centre.map(|c| c.side) {
            Some(CentreSide::Front) => ClosurePlace::CentreFront,
            _ => ClosurePlace::CentreBack,
        };
    }
    if mirror {
        ClosurePlace::Left
    } else if sides.iter().any(|s| of(s).is_some_and(|p| p.pair)) {
        // +X is the left of the body (D15).
        let x: f64 = chain.iter().flat_map(|l| l.spots).map(|p| p.x).sum();
        if x < 0.0 {
            ClosurePlace::Right
        } else {
            ClosurePlace::Left
        }
    } else {
        ClosurePlace::Line
    }
}

/// The edges and the marks of closure `i`, whose chain is `chain`.
fn write_edges<'a>(
    i: usize,
    chain: &[Link],
    table: &SeamTable,
    piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
    out: &mut ClosureSet,
) {
    let c = out.closures[i];
    if c.problem.is_some() {
        return;
    }
    let closure = u32::try_from(i).unwrap_or(u32::MAX);
    for link in chain {
        let seam = &table.seams[link.seam as usize];
        let [start, end] = link.at;
        for (k, side) in seam.sides.iter().enumerate().filter(|(_, s)| !s.twin) {
            // A position of the chain along the printed edge, from its first point.
            let on_edge = |x: f64| {
                let share = ((x - start) / (end - start).max(SAME_MM)).clamp(0.0, 1.0);
                let share = if link.with[k] { share } else { 1.0 - share };
                share * seam.len_mm[k]
            };
            let (lo, hi) = (c.span[0].max(start), c.span[1].min(end));
            out.edges.push(ClosureEdge {
                closure,
                seam: link.seam,
                piece: side.piece,
                edge: side.edge,
                margin_mm: 0.0,
                chain_mm: if link.with[k] {
                    [start, end]
                } else {
                    [end, start]
                },
                open_mm: (hi - lo > SAME_MM).then(|| {
                    let (a, b) = (on_edge(lo), on_edge(hi));
                    [a.min(b), a.max(b)]
                }),
            });
            for (end_of, x, reached) in [
                (ClosureEnd::From, c.span[0], c.reaches[0]),
                (ClosureEnd::To, c.span[1], c.reaches[1]),
            ] {
                // An end between two stretches is on the one the opening is in.
                let here = match end_of {
                    ClosureEnd::From => (start..end).contains(&x),
                    ClosureEnd::To => start < x && x <= end,
                };
                let Some((at, along)) = piece(side.piece)
                    .filter(|_| here)
                    .and_then(|p| along_edge(p.outline, side.edge, on_edge(x)))
                else {
                    continue;
                };
                out.marks.push(ClosureMark {
                    closure,
                    piece: side.piece,
                    edge: side.edge,
                    end: end_of,
                    stop: !reached,
                    slider: end_of == ClosureEnd::To && !c.leads_on,
                    at,
                    along,
                });
            }
        }
    }
}
