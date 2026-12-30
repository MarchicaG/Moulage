//! The flounce of the document on the pattern (M8, `docs/plans/M8-volant.md`, T4): the line it is
//! sewn to, edge after edge of the garment, and the rings to cut.
//!
//! As the waistbands of [`super::bands`], and on what they find: the rings of free border and the
//! openings that reach them ([`BandWork`]). [`FlounceSet::resolve`] measures the line and asks
//! [`mou_pattern::flounce::flounce`] for the rings; [`FlounceSet::cut`] gives them their margins. It
//! is derived data: never in the file. The rings are the first of the pieces that are no region of
//! the body: on the table, on the sheets, in the fabric and in the print they come right after
//! those of the garment.
//!
//! # Which border
//!
//! The first that runs along the line and can have one, whole, whatever other lines it runs
//! along. One with a waistband or a facing has none, nor one that ends at a buttoned centre, whose
//! lap goes past it. The border on the other side of the body, of the same edges mirrored (the
//! other sleeve), has the same flounce: its rings are cut twice, one mirrored.
//!
//! # Where it starts
//!
//! At the opening that reaches the border (a zip, a slit, a centre left open): there it ends too,
//! and its two ends are free. With two openings there is no flounce: it would be two. Without any it
//! is a closed ring, and its own seam goes where it shows least, as that of a band: at the centre
//! back, or at the first seam of the border.
//!
//! # In a seam
//!
//! A line that is sewn has it between its two sides, whole: basted on one piece before the seam is
//! closed, and as long as the shorter side. That piece is the upper one, or the front one if the
//! seam runs up the body more than round it, so that the flounce falls down or back with its right
//! side out; at an armhole the bodice, so that it falls on the sleeve. Its ends are free, unless the seam goes round: it is
//! then closed at the lowest point; a seam the garment has on both sides of the body
//! has it on both. A seam that opens (a zip, a slit, a pocket) has none, nor one that reaches the
//! centre of the body and goes on across it.
//!
//! One that goes round and is crossed by an opening in other seams (the waist of a dress with a zip
//! down its side) starts and ends there, as on a border ([`GarmentFlounce::opens`]): closed, the
//! garment could not be put on.
//!
//! # Where it comes out of the seam
//!
//! In a seam an end of the flounce is not cut square but grows out of the seam line
//! ([`FlounceInput::tapered`]), so that no flap of it lies flat there: at a waist seam and at any
//! other seam or dart the line ends on, and at the border it starts from at the top (a neckline).
//! One that comes down to a hem is cut square there: its corner hangs under the hem, the tail of
//! the cascade. So are the two ends beside an opening, which meet when it is closed.
//!
//! The margin of the inner edge goes past the point by [`FLOUNCE_CUT_MARGIN_MM`], as that of the
//! garment goes past the seam it is crossed by, and the margin of the curve runs on into it: the
//! rolled hem ends inside the seam, and the point is held.
//!
//! # The margins
//!
//! The border of the garment has the margin of the flounce, [`FLOUNCE_INNER_MARGIN_MM`], as long as
//! the flounce is there: a hem is not turned up. The document keeps the margin the user chose. A seam
//! keeps its own.
//!
//! Nothing is allocated once the buffers have grown.

use glam::{DVec2, DVec3};
use mou_io::lang::{DerivedPiece, Lang};
use mou_io::pdf::{FlounceHost, FlounceNote, FlounceRefusal, Flounces};
use mou_pattern::allowance::{CutLine, NotchMark, notch_marks};
use mou_pattern::flounce::{
    FLOUNCE_CUT_MARGIN_MM, FLOUNCE_HEM_MM, FLOUNCE_INNER_MARGIN_MM, FlounceError, FlounceInput,
    FlounceMark, FlouncePiece, flounce,
};
use mou_pattern::outline::PatternPiece;
use mou_pattern::rings::{Crossing, Place, RingEdge, Rings};
use mou_pattern::seams::{NO_NOTCH, Notch, NotchKind, SeamKind, SeamSide};
use mou_pattern::sheet::{CentreSide, EDGE_PAD_MM, Paper, PrintPiece};
use mou_pattern::turn::Turns;

use super::bands::{BandOpening, BandSet, BandWork, BandsInput};
use super::closures::{along_edge, ends_of, runs_along};
use super::facings::{FacingSet, both_sides, same_edge, twin_of};
use super::names::CutName;
use crate::closures::Closures;
use crate::flounces::{FLOUNCE_DEPTH_MIN_MM, FLOUNCE_FULLNESS_MIN, Flounce, FlounceSpec};
use crate::lines::CurveId;
use crate::update::FlounceProblem;

/// Two places closer than this on an edge are the same, mm.
const SAME_MM: f64 = 1e-3;

/// The seam of a notch that is of no seam of the table.
const NO_SEAM: u32 = u32::MAX;

/// The margin of a border the flounce is sewn to, `mm` without it.
pub(super) fn flounced_margin(mm: f64, flounced: bool) -> f64 {
    if flounced {
        FLOUNCE_INNER_MARGIN_MM
    } else {
        mm
    }
}

/// An edge of the garment the flounce is sewn to: stretch `i` of its inner edge is on the `i`-th.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlounceHostEdge {
    /// The piece, by its index in the seam table, and its edge.
    pub piece: u32,
    pub edge: u32,
    pub place: Place,
    /// Whether the flounce runs from the end of the edge to its start, in the order of the outline.
    pub reversed: bool,
    /// The length of the edge as printed and as sewn, mm.
    pub printed_mm: f64,
    pub sewn_mm: f64,
}

impl FlounceHostEdge {
    /// The point `along_mm` from where the flounce comes to the edge, as sewn: mm from the start of
    /// the printed edge.
    pub fn printed_at(&self, along_mm: f64) -> f64 {
        let share = (along_mm / self.sewn_mm).clamp(0.0, 1.0);
        self.printed_mm * if self.reversed { 1.0 - share } else { share }
    }
}

/// The flounce of the document on its garment.
#[derive(Clone, Debug, PartialEq)]
pub struct GarmentFlounce {
    pub curve: CurveId,
    /// What the document asks.
    pub asked: FlounceSpec,
    /// Why there is no flounce: the pattern is then as without it, and what follows is empty.
    pub problem: Option<FlounceProblem>,
    /// The rings: radius, angles, notches.
    pub piece: FlouncePiece,
    /// What it is sewn to, in the order of [`FlounceInput::stretches_mm`].
    pub host: Vec<FlounceHostEdge>,
    /// Between the two sides of a seam; otherwise on a free border.
    pub in_seam: bool,
    /// The seams it is in, as in the seam table, along the line; none on a border.
    pub seams: Vec<u32>,
    /// The line goes round and opens: the two ends of the flounce are at the opening.
    pub opens: bool,
    /// The garment has the line twice, once on each side of the body: so has it the flounce.
    pub pair: bool,
    /// The free border it is on, as [`super::bands::GarmentBand::ring`], and that on the other side.
    pub rings: [Option<u32>; 2],
    /// Its letter as a number, after all the others.
    pub label: u32,
}

impl GarmentFlounce {
    fn new() -> Self {
        Self {
            curve: CurveId(0),
            asked: FlounceSpec {
                depth_mm: FLOUNCE_DEPTH_MIN_MM,
                fullness: FLOUNCE_FULLNESS_MIN,
            },
            problem: None,
            piece: FlouncePiece::new(),
            host: Vec::new(),
            in_seam: false,
            seams: Vec::new(),
            opens: false,
            pair: false,
            rings: [None; 2],
            label: 0,
        }
    }

    fn clear(&mut self) {
        self.problem = None;
        self.piece.clear();
        self.host.clear();
        (self.in_seam, self.opens, self.pair) = (false, false, false);
        self.seams.clear();
        self.rings = [None; 2];
        self.label = 0;
    }

    /// The length of the line it is sewn to, as sewn, mm.
    pub fn len_mm(&self) -> f64 {
        self.host.iter().map(|h| h.sewn_mm).sum()
    }

    /// Whether the two are one flounce on the garment worn: the same rings on the same edges, to
    /// [`SAME_MM`]. A margin changed moves the frame of a piece, and its lengths by a rounding.
    pub fn worn_as(&self, other: &Self) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() < SAME_MM;
        let same_host = |a: &FlounceHostEdge, b: &FlounceHostEdge| {
            (a.piece, a.edge, a.place, a.reversed) == (b.piece, b.edge, b.place, b.reversed)
                && near(a.printed_mm, b.printed_mm)
                && near(a.sewn_mm, b.sewn_mm)
        };
        let (own, its) = (&self.piece, &other.piece);
        (self.in_seam, self.pair, own.closed, own.tapered)
            == (other.in_seam, other.pair, its.closed, its.tapered)
            && near(own.radius_mm, its.radius_mm)
            && near(own.depth_mm, its.depth_mm)
            && own.parts().len() == its.parts().len()
            && self.host.len() == other.host.len()
            && self
                .host
                .iter()
                .zip(&other.host)
                .all(|(a, b)| same_host(a, b))
    }

    /// The edges of the pieces it is sewn to, `(piece, edge)`, once each, in its order.
    pub fn sewn_edges(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        let key = |e: &FlounceHostEdge| (e.piece, e.edge);
        let all = self.host.iter().enumerate();
        all.filter(move |(i, e)| self.host[..*i].iter().all(|b| key(b) != key(e)))
            .map(move |(_, e)| key(e))
    }
}

/// A ring to cut.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlounceCut {
    /// Which of the rings of the flounce it is, of how many.
    pub part: u32,
    pub parts: u32,
    /// "Flounce 1 of 3, cut 1".
    pub name: CutName,
    /// The seam line: see [`FlouncePiece::outline`] for its edges.
    pub piece: PatternPiece,
    pub cut: CutLine,
    /// The notches of the inner edge, but for its corners.
    pub marks: Vec<NotchMark>,
    /// Cut twice, the second mirrored.
    pub pair: bool,
    /// The centre of its arcs, in its frame: what the sizes of a nested print are laid on.
    pub centre: DVec2,
    /// The margin of each edge, and the notches: work.
    widths: Vec<f64>,
    notches: Vec<Notch>,
}

impl FlounceCut {
    /// The ring as the sheets, the fabric and the PDF take it.
    pub fn print(&self) -> PrintPiece<'_> {
        PrintPiece {
            piece: &self.piece,
            cut_line: &self.cut,
            notches: &self.marks,
            name: self.name.bare(),
            mirrored_pair: self.pair,
            centre: &[],
            gather: &[],
        }
    }

    /// The box it takes, in its frame.
    pub fn room(&self) -> [DVec2; 2] {
        self.cut.bbox
    }

    /// The ring `self.part` of `flounce`.
    fn make(&mut self, flounce: &GarmentFlounce) {
        let (rings, part) = (&flounce.piece, self.part as usize);
        self.pair = flounce.pair;
        rings.outline(part, &mut self.piece);
        self.centre = rings.at(part, 0.0, -rings.radius_mm);
        self.widths.clear();
        let edges = 0..self.piece.edges.len();
        self.widths.extend(edges.map(|e| rings.margin_mm(part, e)));
        cut_ring(rings, part, self.centre, &self.piece, &mut self.cut);
        self.notches.clear();
        let own = rings.parts().get(part).map_or(0, |p| p.stretches.start);
        let drawn = rings.notches(part).iter().filter(|n| !n.corner);
        let (piece, notches) = (&self.piece, &mut self.notches);
        notches.extend(drawn.filter_map(|n| {
            // On the edge that ends there, `at_mm` from the start of the ring.
            let edge = n.origins[0].stretch.checked_sub(own)?;
            let before = piece.edges.iter().take(edge as usize).map(|e| e.len_mm);
            notch_at(piece, 0, edge, n.at_mm - before.sum::<f64>())
        }));
        let (widths, cut) = (&self.widths, &self.cut);
        notch_marks(&self.piece, widths, cut, notches, &mut self.marks);
    }
}

/// The notch `mm` along edge `edge` of `outline`, the piece `piece` of the table: of no seam.
fn notch_at(outline: &PatternPiece, piece: u32, edge: u32, mm: f64) -> Option<Notch> {
    let (at, along) = along_edge(outline, edge, mm)?;
    Some(Notch {
        seam: NO_SEAM,
        piece,
        edge,
        s_mm: mm,
        from_start_mm: mm,
        at,
        // Out of the piece, which the outline has on its left (y down).
        dir: along.perp(),
        kind: NotchKind::Along,
        mate: NO_NOTCH,
    })
}

/// The cut line of ring `part`, as `mou_pattern::allowance::cut_line` makes it but for less
/// than 0.1 mm on the arcs and 1 mm at the four corners, square here and not quite on the polygon
/// of the arc: that one joins polygons, which allocates, and a flounce follows the
/// finger. The margins of the two cuts never meet: `mou_pattern::flounce` leaves room for them.
///
/// At an end that tapers the point is not cut as an acute corner is, which would stop the margin of
/// the inner edge short of it: see "Where it comes out of the seam" in the [module docs](self).
fn cut_ring(
    rings: &FlouncePiece,
    part: usize,
    centre: DVec2,
    piece: &PatternPiece,
    out: &mut CutLine,
) {
    out.clear();
    let count = piece.edges.len();
    let (Some(last), Some(own)) = (count.checked_sub(4), rings.parts().get(part)) else {
        return;
    };
    let [end, outer, start] = [last + 1, last + 2, last + 3];
    let inner = rings.radius_mm - FLOUNCE_INNER_MARGIN_MM;
    let far = rings.radius_mm + rings.depth_mm + FLOUNCE_HEM_MM;
    let ray = |p: DVec2| (p - centre).normalize_or_zero();
    let corner = piece.edges[last].line.end as usize - 1;
    let within = piece.points.get(..=corner).unwrap_or(&[]);
    let arc = piece.edge_points(outer);
    let [first, inside @ .., second] = within else {
        return;
    };
    let [one, outside @ .., other] = arc else {
        return;
    };
    // The two cuts: the ray along each, and out of the ring across it.
    let (a, b) = (ray(*first), ray(*second));
    let (out_a, out_b) = (DVec2::new(a.y, -a.x), DVec2::new(-b.y, b.x));
    let [tapers_a, tapers_b] = own.taper_mm.map(|mm| mm > 0.0);
    // The cut at the start, from the inner edge outwards; the other way round it is that at the end.
    let points = &mut out.points;
    if tapers_a {
        let line = piece.edge_points(start);
        let (tip, square) = point_of_taper(line[line.len() - 2] - *first, a, out_a);
        points.extend(square.map(|at| *first + at));
        points.push(*first + tip);
    } else {
        points.push(centre + a * inner + out_a * rings.margin_mm(part, start));
    }
    points.extend(inside.iter().map(|p| centre + ray(*p) * inner));
    if tapers_b {
        let line = piece.edge_points(end);
        let (tip, square) = point_of_taper(line[1] - *second, b, out_b);
        points.push(*second + tip);
        points.extend(square.map(|at| *second + at));
        points.extend(beside_line(line));
        points.push(centre + ray(*one) * far);
    } else {
        let across = out_b * rings.margin_mm(part, end);
        points.push(centre + b * inner + across);
        points.push(centre + ray(*one) * far + across);
    }
    points.extend(outside.iter().map(|p| centre + ray(*p) * far));
    if tapers_a {
        points.push(centre + ray(*other) * far);
        points.extend(beside_line(piece.edge_points(start)));
    } else {
        points.push(centre + ray(*other) * far + out_a * rings.margin_mm(part, start));
    }
    points.push(points[0]);
    let box_of = |[low, high]: [DVec2; 2], p: &DVec2| [low.min(*p), high.max(*p)];
    out.bbox = (out.points.iter()).fold([DVec2::INFINITY, DVec2::NEG_INFINITY], box_of);
    out.grain = piece.grain;
}
/// The corners of the cut past the point of a taper, from the point: the one on the line of the
/// margin of the inner edge, then the one on that of the rolled hem if the two are not one. `into`
/// is the way the finished edge leaves the point into the cloth, `up` the ray there and `out` the way
/// out of the ring across it.
///
/// With `x` along `out` and `y` along `up` the finished edge comes in at the angle `α` and, folded,
/// goes on through the margin: `y = −x tan α`. The line of the hem is `h` beyond it, and meets that
/// of the margin, `y = −m`, at `x = (h + m cos α) / sin α`. At 45° that is 17 mm past the point, more
/// than the seam that crosses there has of margin: the cut is square at [`FLOUNCE_CUT_MARGIN_MM`].
fn point_of_taper(into: DVec2, up: DVec2, out: DVec2) -> (DVec2, Option<DVec2>) {
    let way = into.normalize_or_zero();
    let (sin, cos) = (way.dot(up), -way.dot(out));
    let (hem, margin, most) = (
        FLOUNCE_HEM_MM,
        FLOUNCE_INNER_MARGIN_MM,
        FLOUNCE_CUT_MARGIN_MM,
    );
    let meet = (hem + margin * cos) / sin;
    let on_margin = |x: f64| out * x - up * margin;
    if meet <= most {
        (on_margin(meet), None)
    } else {
        let y = (hem - most * sin) / cos;
        (on_margin(most), Some(out * most + up * y))
    }
}

/// The points of the line of the hem beside those of the taper `line`, part of an outline, but for
/// its end on the outer edge: whichever of the two that is, `line` comes with it.
fn beside_line(line: &[DVec2]) -> impl Iterator<Item = DVec2> + '_ {
    // Out of the piece, which the outline has on its left (y down).
    let normal = |k: usize| Some((*line.get(k + 1)? - line[k]).normalize_or_zero().perp());
    (0..line.len()).map(move |k| {
        let before = k.checked_sub(1).and_then(normal);
        let after = normal(k);
        let (m, n) = match (before, after) {
            (Some(m), Some(n)) => (m, n),
            (one, two) => {
                let only = one.or(two).unwrap_or(DVec2::ZERO);
                (only, only)
            }
        };
        // Where the two lines beside the segments meet.
        line[k] + (m + n) * (FLOUNCE_HEM_MM / (1.0 + m.dot(n)))
    })
}

/// The flounce of a document on its garment: at most one.
#[derive(Clone, Debug)]
pub struct FlounceSet {
    /// The flounce, if `used`; otherwise it waits with its buffers. So `cuts`.
    own: GarmentFlounce,
    used: bool,
    cuts: Vec<FlounceCut>,
    used_cuts: usize,
    /// See [`FlounceSet::joints`].
    joints: Vec<Notch>,
    stretches: Vec<f64>,
    links: Vec<Link>,
}

impl Default for FlounceSet {
    fn default() -> Self {
        Self {
            own: GarmentFlounce::new(),
            used: false,
            cuts: Vec::new(),
            used_cuts: 0,
            joints: Vec::new(),
            stretches: Vec::new(),
            links: Vec::new(),
        }
    }
}

/// Two sets are the same if their flounces and their joints are: the rings are cut from them.
impl PartialEq for FlounceSet {
    fn eq(&self, other: &Self) -> bool {
        self.flounces() == other.flounces() && self.joints == other.joints
    }
}

impl FlounceSet {
    /// The same on the pieces turned: see `scene::nest`.
    pub(super) fn turn(&mut self, turns: &Turns) {
        for host in &mut self.own.host {
            turns.set(host.piece, &mut host.edge);
        }
        for joint in &mut self.joints {
            turns.set(joint.piece, &mut joint.edge);
        }
    }

    /// The flounce of the document, refused or not; none if its line is not on the table.
    pub fn flounces(&self) -> &[GarmentFlounce] {
        let own = std::slice::from_ref(&self.own);
        if self.used { own } else { &[] }
    }

    /// The one that holds.
    pub fn held(&self) -> Option<&GarmentFlounce> {
        self.flounces().iter().find(|r| r.problem.is_none())
    }

    /// The rings to cut, along the line.
    pub fn cuts(&self) -> &[FlounceCut] {
        &self.cuts[..self.used_cuts]
    }

    /// Why the flounce the document asks for is not there.
    pub fn why_not(&self) -> Option<FlounceProblem> {
        self.flounces().iter().find_map(|r| r.problem)
    }

    /// Whether the flounce that holds is sewn to the free border `ring`.
    pub fn on(&self, ring: u32) -> bool {
        self.held().is_some_and(|r| r.rings.contains(&Some(ring)))
    }

    /// The notches the garment needs where the flounce has one and it has none, with no seam; pieces
    /// by their index in the seam table.
    pub fn joints(&self) -> &[Notch] {
        &self.joints
    }

    pub fn is_empty(&self) -> bool {
        !self.used
    }

    /// Empties it, keeping the buffers.
    pub fn clear(&mut self) {
        self.used = false;
        self.used_cuts = 0;
        self.joints.clear();
    }

    /// Reads the flounce `asked` of a garment, of which `bands` and `facings` are those just found on
    /// the same `input`, and `closures` those of its document. The rings are not cut yet:
    /// [`FlounceSet::cut`]. `false` if the line is no border and no seam of the garment; one not ready
    /// yet is not asked.
    pub(super) fn resolve(
        &mut self,
        asked: Option<Flounce>,
        closures: &Closures,
        input: &BandsInput<'_>,
        (bands, facings): (&BandSet, &FacingSet),
        work: &mut BandWork,
    ) -> bool {
        self.clear();
        let Some(Flounce { on, spec }) = asked else {
            return true;
        };
        if input.pieces.is_empty() {
            return true;
        }
        let _span = tracing::trace_span!("flounce").entered();
        work.read(input);
        if work.rings.missing > 0 {
            return true;
        }
        let own = &mut self.own;
        own.clear();
        (own.curve, own.asked) = (on, spec);
        let along = |piece: u32, edge: u32| {
            let body = input.bodies.get(piece as usize);
            body.is_some_and(|b| runs_along(b.mesh, edge, on.0).is_some())
        };
        let mut found = None;
        for ring in 0..work.rings.rings.len() {
            let mut edges = work.rings.edges_of(ring).iter();
            if !edges.any(|e| along(e.piece, e.edge)) {
                continue;
            }
            let of = border(input, (bands, facings), work, ring, own)
                .and_then(|()| shape(own, &mut self.stretches));
            // The first reason, unless another border can have it.
            if of.is_ok() || found.is_none() {
                found = Some(of);
            }
            if of.is_ok() {
                break;
            }
        }
        if found.is_none() {
            let pocket = closures.pockets().any(|(curve, _)| curve == on);
            found = in_seam(input, on, &work.openings, &mut self.links, own).map(|of| {
                of?;
                if pocket {
                    return Err(FlounceProblem::Opening);
                }
                shape(own, &mut self.stretches)
            });
        }
        let Some(found) = found else {
            return false;
        };
        if let Err(problem) = found {
            own.clear();
            own.problem = Some(problem);
        }
        self.used = true;
        self.find_joints(input);
        true
    }

    /// Fills `joints`: the notches of the rings inside an edge of the garment, once each. At a seam
    /// or a corner the garment has the seam to match.
    fn find_joints(&mut self, input: &BandsInput<'_>) {
        let own = &self.own;
        for part in 0..own.piece.parts().len() {
            for notch in own.piece.notches(part) {
                if !matches!(notch.mark, FlounceMark::Joint | FlounceMark::Between) {
                    continue;
                }
                // The two origins inside a stretch are one point.
                let origin = notch.origins[0];
                let Some(host) = own.host.get(origin.stretch as usize) else {
                    continue;
                };
                let Some(outline) = input.pieces.get(host.piece as usize).map(|p| p.outline) else {
                    continue;
                };
                let mm = host.printed_at(origin.along_mm);
                // A joint is in two rings, and the two halves of a piece on the fold are one edge.
                let again = |j: &Notch| {
                    (j.piece, j.edge) == (host.piece, host.edge) && (j.s_mm - mm).abs() < SAME_MM
                };
                if !self.joints.iter().any(again) {
                    let new = notch_at(outline, host.piece, host.edge, mm);
                    self.joints.extend(new);
                }
            }
        }
    }

    /// Gives the flounce its letter. Before it is compared with the one shown.
    pub(super) fn set_label(&mut self, label: u32) {
        self.own.label = if self.own.problem.is_none() { label } else { 0 };
    }

    /// Writes the names of the rings.
    pub(super) fn set_names(&mut self, lang: Lang) {
        for cut in &mut self.cuts[..self.used_cuts] {
            let (part, parts, pair) = (cut.part, cut.parts, cut.pair);
            cut.name
                .write(DerivedPiece::Flounce { part, parts, pair }, |_| {}, lang);
        }
    }

    /// Cuts the rings.
    pub(super) fn cut(&mut self) {
        self.used_cuts = 0;
        if !self.used {
            return;
        }
        let count = small(self.own.piece.parts().len());
        for part in 0..count {
            if self.used_cuts == self.cuts.len() {
                self.cuts.push(FlounceCut::default());
            }
            let cut = &mut self.cuts[self.used_cuts];
            (cut.part, cut.parts) = (part, count);
            cut.make(&self.own);
            self.used_cuts += 1;
        }
    }
}

/// Puts `own` on the free border `ring`: what it is sewn to, from where it starts.
fn border(
    input: &BandsInput<'_>,
    (bands, facings): (&BandSet, &FacingSet),
    work: &BandWork,
    ring: usize,
    own: &mut GarmentFlounce,
) -> Result<(), FlounceProblem> {
    let rings = &work.rings;
    let edges = rings.edges_of(ring);
    let banded = bands.bands().iter().filter(|b| b.problem.is_none());
    let mut banded = banded.flat_map(|b| &b.edges);
    if banded.any(|b| edges.iter().any(|e| same_edge(b, e))) {
        return Err(FlounceProblem::Band);
    }
    let mut cuffed = bands.held_cuffs().flat_map(|c| &c.band.edges);
    if cuffed.any(|b| edges.iter().any(|e| same_edge(b, e))) {
        return Err(FlounceProblem::Cuff);
    }
    if input.collars.collared(small(ring)) {
        return Err(FlounceProblem::Collar);
    }
    if facings.faced(small(ring)) {
        return Err(FlounceProblem::Facing);
    }
    // Half a garment has borders that close along its middle.
    if !rings.rings[ring].closed || !(input.mirror || both_sides(input)) {
        return Err(FlounceProblem::NotClosed);
    }
    let twin = twin_of(rings, ring);
    let both = [Some(ring), twin.map(|t| t as usize)];
    let laps = input.laps.iter().flat_map(|l| ends(input, l.piece, l.edge));
    let mut laps = laps.filter_map(|(piece, corner)| step(rings, both, piece, corner));
    if laps.next().is_some() {
        return Err(FlounceProblem::Buttons);
    }
    let zips = work.openings.iter().map(|o| o.corner);
    // A seam the garment has twice opens on the traced side only, as in `bands`.
    let zips = zips.map(|c| (c.piece, c.corner));
    let mut opening = None;
    for (piece, corner) in zips.chain(slit_corners(input)) {
        let Some(at) = step(rings, both, piece, corner) else {
            continue;
        };
        // On one side of the body only, the two would not be the same.
        if twin.is_some() || opening.is_some_and(|o| o != at) {
            return Err(FlounceProblem::Openings);
        }
        opening = Some(at);
    }
    let start = opening.map(|(_, step)| step);
    walk(input, rings, ring, start, &mut own.host);
    own.piece.closed = opening.is_none();
    own.opens = opening.is_some();
    own.piece.tapered = [false; 2];
    own.pair = twin.is_some();
    own.rings = [Some(small(ring)), twin];
    Ok(())
}

/// A seam along the line of the flounce, read on the side the flounce is on.
#[derive(Clone, Copy, Debug)]
struct Link {
    seam: u32,
    /// Its side with the outline along the line (0), and against it (1): piece and edge.
    sides: [(u32, u32); 2],
    /// Of a seam along the centre of the body, whose two sides are one edge and its mirror image,
    /// which of `sides` is the edge itself.
    centre: Option<usize>,
    /// The vertices of the cut where it starts and ends, in the order of the line.
    ends: [u32; 2],
    /// Its place along the line.
    order: i64,
    /// How far it goes up the body and how long it is there, mm.
    rise_mm: f64,
    on_body_mm: f64,
    /// The height it starts at, mm.
    from_y: f64,
}

/// Puts `own` in the seams along line `on`; `None` if the line is not sewn.
fn in_seam(
    input: &BandsInput<'_>,
    on: CurveId,
    openings: &[BandOpening],
    links: &mut Vec<Link>,
    own: &mut GarmentFlounce,
) -> Option<Result<(), FlounceProblem>> {
    let mut dart = false;
    links.clear();
    for (k, seam) in (0..).zip(&input.table.seams) {
        let [a, b] = seam.sides;
        let mesh = |piece: u32| input.bodies.get(piece as usize).map(|b| b.mesh);
        let along = |s: &SeamSide| runs_along(mesh(s.piece)?, s.edge, on.0);
        let Some((against, forward)) = along(&a) else {
            continue;
        };
        if seam.kind == SeamKind::Dart {
            dart = true;
            continue;
        }
        let read = || {
            let body = input.bodies.get(a.piece as usize)?;
            let mut v = ends_of(body.mesh, a.edge)?;
            if against {
                v.reverse();
            }
            let spot = |v: u32| body.pos.get(v as usize).copied();
            let point = |v: u32| body.mesh.source.get(v as usize).copied();
            let way = spot(v[1])? - spot(v[0])?;
            Some(([point(v[0])?, point(v[1])?], way, spot(v[0])?.y))
        };
        let Some((ends, way, from_y)) = read() else {
            continue;
        };
        let (own_side, other) = ((a.piece, a.edge), (b.piece, b.edge));
        links.push(Link {
            seam: k,
            sides: if against {
                [other, own_side]
            } else {
                [own_side, other]
            },
            centre: b.twin.then_some(usize::from(against)),
            ends,
            order: if forward {
                i64::from(seam.arc)
            } else {
                -i64::from(seam.arc)
            },
            rise_mm: way.y,
            on_body_mm: way.length(),
            from_y,
        });
    }
    if links.is_empty() {
        return dart.then_some(Err(FlounceProblem::Sewn));
    }
    Some(chain(input, links).and_then(|closed| lay_in(input, openings, links, closed, own)))
}

/// Puts the seams of a line one after the other, and says whether it goes round. A line sewn in
/// two places would have two flounces.
fn chain(input: &BandsInput<'_>, links: &mut [Link]) -> Result<bool, FlounceProblem> {
    let after = |a: &Link, b: &Link| a.ends[1] == b.ends[0] || over_darts(input, a, b);
    let first = (0..links.len())
        .filter(|&i| !links.iter().any(|l| after(l, &links[i])))
        .min_by_key(|&i| links[i].order)
        .or_else(|| (0..links.len()).min_by_key(|&i| links[i].order));
    links.swap(0, first.unwrap_or(0));
    for k in 1..links.len() {
        let next = (k..links.len())
            .filter(|&i| after(&links[k - 1], &links[i]))
            .min_by_key(|&i| links[i].order);
        links.swap(k, next.ok_or(FlounceProblem::Openings)?);
    }
    let [first, last] = [&links[0], &links[links.len() - 1]];
    let closed = first.ends[0] == last.ends[1] || (links.len() > 1 && after(last, first));
    if closed {
        let height = |i: &usize| links[*i].from_y;
        let lowest = (0..links.len()).min_by(|a, b| height(a).total_cmp(&height(b)));
        links.rotate_left(lowest.unwrap_or(0));
    }
    Ok(closed)
}

/// Whether `b` comes after `a` along the outline of a piece but for the legs of its darts.
fn over_darts(input: &BandsInput<'_>, a: &Link, b: &Link) -> bool {
    [0, 1].into_iter().any(|side| {
        let ((piece, from), (of, to)) = (a.sides[side], b.sides[side]);
        let Some(outline) = input.pieces.get(piece as usize).map(|p| p.outline) else {
            return false;
        };
        let count = small(outline.edges.len());
        if piece != of || from >= count || to >= count {
            return false;
        }
        let (from, to) = if side == 0 { (from, to) } else { (to, from) };
        let mut between = (1..count)
            .map(|k| (from + k) % count)
            .take_while(|&e| e != to);
        between.all(|e| {
            let seam = input.table.seam_of(piece as usize, e as usize);
            seam.is_some_and(|s| input.table.seams[s as usize].kind == SeamKind::Dart)
        })
    })
}

/// Whether a line that closes goes round the body, an arm or a leg, with a piece above it and one
/// below, and not round an armhole: whether the surface it bounds faces up more than sideways. Its
/// normal is the vector area `½ Σ pₖ × pₖ₊₁`, the same whatever the origin and however uneven the
/// points.
fn lies_flat(input: &BandsInput<'_>, links: &[Link]) -> bool {
    // The outline of side 0 runs along the line.
    let points = links.iter().flat_map(|l| {
        let (piece, edge) = l.sides[0];
        let body = input.bodies.get(piece as usize);
        let rim = body.and_then(|b| Some((b, b.mesh.rim_arcs.get(edge as usize)?)));
        rim.into_iter().flat_map(|(body, arc)| {
            let rim = &body.mesh.rim;
            let on = move |k: u32| rim.get(k as usize % rim.len().max(1));
            (arc.rim.start..=arc.rim.end)
                .filter_map(on)
                .filter_map(|&v| body.pos.get(v as usize).copied())
        })
    });
    let mut ends: Option<[DVec3; 2]> = None;
    let mut area = DVec3::ZERO;
    for p in points {
        let [first, last] = ends.unwrap_or([p; 2]);
        area += (last - first).cross(p - first);
        ends = Some([first, p]);
    }
    area.y.abs() * std::f64::consts::SQRT_2 > area.length()
}

/// Which side of the line the flounce is on, 0 or 1 as in [`Link::sides`]: that of the pieces that
/// are higher, or more to the front along a line that goes up more than round, or nearer the middle
/// of the body round an armhole ([`lies_flat`]).
fn side_of(input: &BandsInput<'_>, links: &[Link], closed: bool) -> usize {
    let rise: f64 = links.iter().map(|l| l.rise_mm.abs()).sum();
    let long: f64 = links.iter().map(|l| l.on_body_mm).sum();
    let up = rise * std::f64::consts::SQRT_2 > long;
    let round = closed && !lies_flat(input, links);
    let place = |side: usize| {
        let of = |l: &Link| {
            let body = input.bodies.get(l.sides[side].0 as usize)?;
            let sum: DVec3 = body.pos.iter().sum();
            let middle = sum / f64::from(small(body.pos.len()).max(1));
            Some(match (round, up && !closed) {
                (true, _) => -middle.x.abs(),
                (false, true) => middle.z,
                (false, false) => middle.y,
            })
        };
        links.iter().filter_map(of).sum::<f64>()
    };
    usize::from(place(1) > place(0) + SAME_MM)
}

/// Whether what is past the start of `link`, or past its end, is a hem of its two pieces.
fn at_hem(input: &BandsInput<'_>, link: &Link, start: bool) -> bool {
    let sides = [0, 1].into_iter();
    let mut own = sides.filter(|&side| link.centre.is_none_or(|own| own == side));
    own.all(|side| {
        let (piece, edge) = link.sides[side];
        let hems = input.hems.get(piece as usize).copied().unwrap_or(&[]);
        let count = hems.len().max(1);
        // The outline of side 0 runs along the line.
        let by = if start == (side == 0) { count - 1 } else { 1 };
        hems.get((edge as usize + by) % count) == Some(&true)
    })
}

/// Whether an opening of the garment goes across the line where `before` ends and `after` starts:
/// whether an edge left open ends there on both sides of the line. A zip that stops at the line does
/// not cut it.
fn crossed(input: &BandsInput<'_>, openings: &[BandOpening], before: &Link, after: &Link) -> bool {
    let vertex = |piece: u32, edge: u32, last: bool| {
        let mesh = input.bodies.get(piece as usize)?.mesh;
        let own = ends_of(mesh, edge)?[usize::from(last)];
        mesh.source.get(own as usize).copied()
    };
    let at = [before.ends[1], after.ends[0]];
    let here = |piece, edge, last| vertex(piece, edge, last).is_some_and(|v| at.contains(&v));
    let open = |piece: u32| {
        // Those that reach a border or lead into another: a corner is the start of its edge.
        let corners = openings.iter().map(|o| o.corner);
        let mut corners = corners.filter(|c| c.piece == piece);
        let mut edges = [input.closures, input.slits]
            .into_iter()
            .flat_map(|set| set.edges.iter().map(move |e| (set, e)))
            .filter(|(_, e)| e.piece == piece && e.open_mm.is_some());
        corners.any(|c| here(piece, c.corner, false))
            || edges.any(|(set, e)| {
                let Some(of) = set.closures.get(e.closure as usize) else {
                    return false;
                };
                let within = |mm: f64| mm > of.span[0] - SAME_MM && mm < of.span[1] + SAME_MM;
                let mut ends = [false, true].into_iter().zip(e.chain_mm);
                ends.any(|(last, mm)| within(mm) && here(piece, e.edge, last))
            })
    };
    [0, 1]
        .into_iter()
        .all(|side| open(before.sides[side].0) || open(after.sides[side].0))
}

/// Lays `own` along the seams `links`, one after the other, `closed` if they go round: from where an
/// opening crosses them, if one does.
fn lay_in(
    input: &BandsInput<'_>,
    openings: &[BandOpening],
    links: &mut [Link],
    closed: bool,
    own: &mut GarmentFlounce,
) -> Result<(), FlounceProblem> {
    // Half a garment has half of what is on it.
    if !(input.mirror || both_sides(input)) {
        return Err(FlounceProblem::NotClosed);
    }
    let ours = |seam: u32| links.iter().any(|l| l.seam == seam);
    let mut opened = input.closures.edges.iter().chain(&input.slits.edges);
    let runs = &input.table.seams;
    // The opening found by itself says the first seam of its run.
    let run = |seam: u32| runs.get(seam as usize).map(|s| s.run);
    let mut found = input.found.iter().map(|o| run(o.run));
    if opened.any(|e| e.open_mm.is_some() && ours(e.seam))
        || found.any(|of| links.iter().any(|l| run(l.seam) == of))
    {
        return Err(FlounceProblem::Opening);
    }
    let own_side = links.iter().find_map(|l| l.centre);
    let centre = own_side.is_some();
    // An edge along the centre at an end of the line, on either piece.
    let at_centre = |piece: u32, edge: u32, first: bool| {
        let sides = input.sides.get(piece as usize).copied().unwrap_or(&[]);
        let count = sides.len().max(1);
        let next = if first {
            edge as usize + count - 1
        } else {
            edge as usize + 1
        };
        sides.get(next % count).is_some_and(Option::is_some)
    };
    let [first, last] = [&links[0], &links[links.len() - 1]];
    let reaches = [0, 1].into_iter().any(|side| {
        let ((p, e), (q, f)) = (first.sides[side], last.sides[side]);
        at_centre(p, e, side == 0) || at_centre(q, f, side == 1)
    });
    if input.mirror && !centre && !closed && reaches {
        return Err(FlounceProblem::Centre);
    }
    let count = links.len();
    let mut cuts = (0..count).filter(|&k| {
        // The first follows the last only round a line that closes.
        (k > 0 || closed) && crossed(input, openings, &links[(k + count - 1) % count], &links[k])
    });
    let cut = cuts.next();
    if let Some(at) = cut {
        // In the middle of a line that does not close it would be two; a seam the garment has twice
        // opens on the traced side only.
        if !closed {
            return Err(FlounceProblem::Opening);
        }
        if cuts.next().is_some() || input.mirror && !centre {
            return Err(FlounceProblem::Openings);
        }
        links.rotate_left(at);
    }
    let links = &*links;
    let side = own_side.unwrap_or_else(|| side_of(input, links, closed));
    let host = |l: &Link| {
        let seam = &runs[l.seam as usize];
        // The side of the table that is side `side` of the line.
        let k = usize::from((seam.sides[0].piece, seam.sides[0].edge) != l.sides[side]);
        let sewn = |k: usize| seam.len_mm[k] / seam.fullness[k];
        FlounceHostEdge {
            piece: seam.sides[k].piece,
            edge: seam.sides[k].edge,
            place: Place::default(),
            // As on a border: against the outline, with the piece below the line.
            reversed: true,
            printed_mm: seam.len_mm[k],
            sewn_mm: sewn(0).min(sewn(1)),
        }
    };
    own.host.clear();
    own.host.extend(links.iter().map(host));
    own.seams.clear();
    own.seams.extend(links.iter().map(|l| l.seam));
    let [first, last] = [&links[0], &links[count - 1]];
    let mut tapered =
        [(first, true), (last, false)].map(|(l, start)| cut.is_none() && !at_hem(input, l, start));
    // The outline of side 0 runs along the line, and the flounce against the outline.
    if side == 0 {
        tapered.reverse();
        own.host.reverse();
        own.seams.reverse();
    }
    own.in_seam = true;
    own.opens = cut.is_some();
    own.piece.closed = closed && cut.is_none();
    own.piece.tapered = tapered;
    own.pair = input.mirror && !centre;
    Ok(())
}

/// Makes the rings of `own` for the line it is on; [`FlouncePiece::closed`] says whether that closes,
/// [`FlouncePiece::tapered`] how it ends.
fn shape(own: &mut GarmentFlounce, stretches: &mut Vec<f64>) -> Result<(), FlounceProblem> {
    stretches.clear();
    stretches.extend(own.host.iter().map(|h| h.sewn_mm));
    let input = FlounceInput {
        stretches_mm: stretches,
        closed: own.piece.closed,
        tapered: own.piece.tapered,
        depth_mm: own.asked.depth_mm,
        fullness: own.asked.fullness,
        // One ring has to fit the larger sheet: on the small ones a piece goes over several.
        sheet_mm: Paper::A0.printable_mm() - DVec2::splat(2.0 * EDGE_PAD_MM),
    };
    flounce(&input, &mut own.piece).map_err(|err| match err {
        FlounceError::NoLength | FlounceError::TooShort => FlounceProblem::Short,
        FlounceError::TooLong => FlounceProblem::Long,
        FlounceError::Spec | FlounceError::DoesNotFit => FlounceProblem::Shape,
    })
}

/// The two corners of edge `edge` of piece `piece`.
fn ends(input: &BandsInput<'_>, piece: u32, edge: u32) -> [(u32, u32); 2] {
    let outline = input.pieces.get(piece as usize).map(|p| p.outline);
    let count = outline.map_or(1, |o| small(o.edges.len()).max(1));
    [(piece, edge), (piece, (edge + 1) % count)]
}

/// The corners the slits that hold start from.
fn slit_corners<'a>(input: &'a BandsInput<'a>) -> impl Iterator<Item = (u32, u32)> + 'a {
    let open = input.slits.edges.iter().filter(|e| e.open_mm.is_some());
    open.flat_map(|e| {
        let at = ends(input, e.piece, e.edge).into_iter().zip(e.chain_mm);
        at.filter(|(_, mm)| mm.abs() < SAME_MM)
            .map(|(corner, _)| corner)
    })
}

/// Which of the borders `both` passes the corner, and the step it comes to it with.
fn step(
    rings: &Rings,
    both: [Option<usize>; 2],
    piece: u32,
    corner: u32,
) -> Option<(usize, usize)> {
    let (piece, corner) = (piece as usize, corner as usize);
    let mut all = both.into_iter().flatten();
    all.find_map(|ring| Some((ring, rings.step_to(ring, piece, corner, Place::default())?)))
}

/// Writes into `out` the edges of border `ring` in the order of the flounce: from left to right with
/// the flounce above the line, as [`mou_pattern::band`] walks them. From the point step `opening`
/// comes to, or from where the seam of a closed one shows least.
fn walk(
    input: &BandsInput<'_>,
    rings: &Rings,
    ring: usize,
    opening: Option<usize>,
    out: &mut Vec<FlounceHostEdge>,
) {
    let edges = rings.edges_of(ring);
    let count = edges.len();
    let back = || {
        let sides = (0..).zip(input.sides);
        let mut corners = sides.flat_map(|(p, sides)| {
            let back = (0..).zip(*sides);
            let back = back.filter(|(_, side)| **side == Some(CentreSide::Back));
            back.flat_map(move |(e, _)| ends(input, p, e))
        });
        corners.find_map(|(p, c)| step(rings, [Some(ring), None], p, c))
    };
    let seam = |e: &RingEdge| {
        let Crossing::Seam(k) = e.next else {
            return false;
        };
        let seam = input.table.seams.get(k as usize);
        seam.is_some_and(|s| s.kind != SeamKind::Dart)
    };
    let comes = opening
        .or_else(|| back().map(|(_, step)| step))
        .or_else(|| edges.iter().position(seam))
        .unwrap_or(count.saturating_sub(1));
    // The outline of a piece runs anticlockwise as seen from outside: with the flounce above the
    // border and the piece below, from right to left. A mirrored piece the other way round.
    let to_right = |e: &RingEdge| e.reversed != e.place.across();
    let same_way = edges.first().is_some_and(to_right);
    out.clear();
    out.extend((0..count).map(|k| {
        let i = if same_way {
            (comes + 1 + k) % count
        } else {
            (comes + count - k) % count
        };
        let e = &edges[i];
        FlounceHostEdge {
            piece: e.piece,
            edge: e.edge,
            place: e.place,
            reversed: e.reversed == same_way,
            printed_mm: e.printed_mm,
            sewn_mm: e.sewn_mm,
        }
    }));
}

/// The flounce for the PDF; `first`: how many pieces are before its rings.
pub(crate) fn print_flounces(set: &FlounceSet, first: usize) -> Flounces {
    let note = |r: &GarmentFlounce| FlounceNote {
        id: r.curve.0,
        label: r.label,
        first: small(first),
        piece: r.piece.clone(),
        host: (r.host.iter())
            .map(|h| FlounceHost {
                piece: h.piece,
                edge: h.edge,
                reversed: h.reversed,
                printed_mm: h.printed_mm,
                sewn_mm: h.sewn_mm,
            })
            .collect(),
        seams: r.seams.clone(),
        opens: r.opens,
        pair: r.pair,
        refused: r.problem.map(|why| match why {
            FlounceProblem::Band => FlounceRefusal::Band,
            FlounceProblem::Facing => FlounceRefusal::Facing,
            FlounceProblem::Collar => FlounceRefusal::Collar,
            FlounceProblem::Cuff => FlounceRefusal::Cuff,
            FlounceProblem::NotClosed => FlounceRefusal::NotClosed,
            FlounceProblem::Buttons => FlounceRefusal::Buttons,
            FlounceProblem::Openings => FlounceRefusal::Openings,
            FlounceProblem::Sewn => FlounceRefusal::Sewn,
            FlounceProblem::Opening => FlounceRefusal::Opening,
            FlounceProblem::Centre => FlounceRefusal::Centre,
            FlounceProblem::Short => FlounceRefusal::Short,
            FlounceProblem::Long => FlounceRefusal::Long,
            FlounceProblem::Shape => FlounceRefusal::Shape,
        }),
    };
    Flounces {
        flounces: set.flounces().iter().map(note).collect(),
    }
}

fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use mou_pattern::allowance::{AllowanceWorkspace, Allowances, cut_line};

    use super::*;

    /// The cut line written by hand is that of any other piece: closed and open, one ring and many.
    #[test]
    fn the_cut_line_of_a_ring_is_that_of_a_piece() {
        for (stretches_mm, closed, tapered) in [
            (&[180.0, 95.5][..], false, [false; 2]),
            (&[612.3, 640.0, 611.9][..], true, [false; 2]),
            (&[400.0, 400.0, 377.7][..], false, [false; 2]),
            (&[539.1][..], false, [false, true]),
            (&[539.1][..], false, [true, false]),
            (&[180.0, 95.5][..], false, [true; 2]),
            (&[150.0][..], false, [true; 2]),
            (&[400.0, 400.0, 377.7][..], false, [true; 2]),
        ] {
            for (depth_mm, fullness) in [(80.0, 2.0), (50.0, 3.0), (150.0, 1.5)] {
                let mut own = GarmentFlounce::new();
                own.asked = FlounceSpec { depth_mm, fullness };
                (own.piece.closed, own.piece.tapered) = (closed, tapered);
                own.host
                    .extend(stretches_mm.iter().map(|&mm| FlounceHostEdge {
                        piece: 0,
                        edge: 0,
                        place: Place::default(),
                        reversed: false,
                        printed_mm: mm,
                        sewn_mm: mm,
                    }));
                assert_eq!(shape(&mut own, &mut Vec::new()), Ok(()));
                for part in 0..small(own.piece.parts().len()) {
                    let mut ring = FlounceCut {
                        part,
                        parts: 9,
                        ..FlounceCut::default()
                    };
                    ring.make(&own);
                    let points = points_of(&own.piece, &ring);
                    same_cut(&ring, &points);
                    for p in points {
                        held(&ring, p);
                    }
                }
            }
        }
    }

    /// Where a ring comes out of the seam line.
    fn points_of(rings: &FlouncePiece, ring: &FlounceCut) -> Vec<DVec2> {
        let part = &rings.parts()[ring.part as usize];
        let at = |along| rings.at(ring.part as usize, along, 0.0);
        let ends = [at(0.0), at(part.len_mm)].into_iter().zip(part.taper_mm);
        ends.filter(|(_, mm)| *mm > 0.0).map(|(p, _)| p).collect()
    }

    fn far(p: DVec2, line: &[DVec2]) -> f64 {
        let to = |w: &[DVec2]| {
            let along = w[1] - w[0];
            let t = (p - w[0]).dot(along) / along.length_squared().max(1e-12);
            p.distance(w[0] + along * t.clamp(0.0, 1.0))
        };
        line.windows(2).map(to).fold(f64::INFINITY, f64::min)
    }

    /// The point `p` of a taper has the margin of the seam all round it but for that of the hem, and
    /// no cloth there is thinner than a hem can be rolled on.
    fn held(ring: &FlounceCut, p: DVec2) {
        let up = (p - ring.centre).normalize();
        let inside = |q: DVec2| {
            let line = &ring.cut.points;
            let crossed = line.windows(2).filter(|w| {
                (w[0].y > q.y) != (w[1].y > q.y)
                    && q.x < w[0].x + (q.y - w[0].y) / (w[1].y - w[0].y) * (w[1].x - w[0].x)
            });
            crossed.count() % 2 == 1
        };
        // Out of the ring, whichever of its ends this is.
        let along = up.perp();
        let near = |way: f64| far(p + along * way, &ring.piece.points);
        let out = if near(8.0) > near(-8.0) {
            along
        } else {
            -along
        };
        assert!((far(p, &ring.cut.points) - FLOUNCE_HEM_MM).abs() < 0.1);
        assert!(inside(p - up * 9.9), "no margin under the point");
        // The finished edge, folded, goes on inside the margin until it ends.
        let line = &ring.piece.points;
        let next = line
            .iter()
            .filter(|q| {
                q.distance(p) > 1e-6 && (q.distance(ring.centre) > p.distance(ring.centre) + 1e-6)
            })
            .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
            .expect("a next point");
        let fold = (p - *next).normalize();
        let reach = |way: DVec2| {
            let steps = (1..400).map(|k| 0.1 * f64::from(k));
            steps
                .take_while(|&mm| inside(p + way * mm))
                .last()
                .unwrap_or(0.0)
        };
        assert!(reach(fold) > 9.8, "{} mm of fold", reach(fold));
        // Square to it, from the raw edge of the hem to that of the margin.
        let across = fold.perp() * fold.perp().dot(up).signum();
        assert!(reach(across) + reach(-across) > 14.8, "a sliver");
        // Past the point, no more than the margin of the seam that crosses there.
        let past = ring.cut.points.iter().filter(|q| q.distance(p) < 20.0);
        let most = past.map(|q| (*q - p).dot(out)).fold(0.0, f64::max);
        assert!(
            (5.0..=FLOUNCE_CUT_MARGIN_MM + 1e-9).contains(&most),
            "{most}"
        );
    }

    /// Whether the closed line does not cross itself.
    fn simple(line: &[DVec2]) -> bool {
        let n = line.len() - 1;
        let side = mou_math::orient2d;
        let cross = |a: DVec2, b: DVec2, c: DVec2, d: DVec2| {
            side(a, b, c) * side(a, b, d) <= 0.0 && side(c, d, a) * side(c, d, b) <= 0.0
        };
        !(0..n).any(|i| {
            (i + 2..n)
                .filter(|&j| i > 0 || j < n - 1)
                .any(|j| cross(line[i], line[i + 1], line[j], line[j + 1]))
        })
    }

    /// `points`: where it comes out of the seam, cut otherwise on purpose.
    fn same_cut(ring: &FlounceCut, points: &[DVec2]) {
        assert!(simple(&ring.cut.points), "ring {}", ring.part);
        let allowances = Allowances {
            widths: &ring.widths,
            centre_x: f64::NAN,
            centre: &[],
        };
        let mut cut = CutLine::new();
        let mut ws = AllowanceWorkspace::new();
        cut_line(&ring.piece, allowances, &mut ws, &mut cut).expect("a cut line");
        // The corner of a polygon is out of square by half a step of its arc, and the rules of the
        // corners mirror one margin in the other: up to a whole step, over margins of 10 mm.
        let arcs = [0, ring.piece.edges.len() - 2].map(|e| ring.piece.edge_points(e));
        let step = |arc: &[DVec2]| (arc[0] - ring.centre).angle_to(arc[1] - ring.centre).abs();
        let square = 0.1 + 10.0 * arcs.map(step).into_iter().fold(0.0, f64::max);
        assert!(square < 1.0, "{square}");
        // Within the two margins of a corner of the seam line.
        let last = ring.piece.edges.len() - 1;
        let corners = [0, last - 2, last - 1, last];
        let corners = corners.map(|e| ring.piece.edge_points(e)[0]);
        let most = |p: DVec2| {
            let at_corner = corners.iter().any(|c| c.distance(p) < 16.0);
            if at_corner { square } else { 0.1 }
        };
        for (from, to) in [(&ring.cut, &cut), (&cut, &ring.cut)] {
            for p in &from.points {
                if points.iter().any(|q| q.distance(*p) < 25.0) {
                    continue;
                }
                let off = far(*p, &to.points);
                assert!(off < most(*p), "{off} at {p}, ring {}", ring.part);
            }
        }
        if points.is_empty() {
            assert!(ring.cut.bbox[0].distance(cut.bbox[0]) < square);
            assert!(ring.cut.bbox[1].distance(cut.bbox[1]) < square);
        }
    }
}
