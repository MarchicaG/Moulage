//! The waistbands on the garment as worn (M8-T17, D179, D190): a strip of the renderer alone, sewn to
//! the ring of free border its [`GarmentBand`] is on. The solver never sees it.
//!
//! # What the renderer gets
//!
//! - [`BandColumn`], one after the other along the band: between which two vertices of the border
//!   it stands, and how far along the band it is. The renderer reads where those vertices are on
//!   the GPU and raises the strip straight up from there, off the skin of the field the garment
//!   collides with (D190): this module knows neither place.
//! - [`BandHead`], one per band: its height, the ring its columns stand on, its button.
//!
//! The height is in the head alone: a band whose height is dragged keeps its columns
//! ([`WornBands::set_heights`]) and the garment is not built again.
//!
//! # Along the band
//!
//! From left to right as `mou_pattern::band` runs: from the opening, or from the seam of the
//! band. Every vertex of the border has a column, the two sides of a seam share one. With an
//! opening the band goes on under its own start for the overlap, so the first
//! [`BandPiece::overlap_mm`](mou_pattern::band::BandPiece) lie on two layers: their `lift`.
//!
//! At a buttoned centre (M8) the band goes past it at both ends, as the laps of the garment do:
//! it starts [`BandPiece::lap_mm`](mou_pattern::band::BandPiece) before the centre, between two
//! vertices of the border if need be, and ends as far beyond. The end above is the one sewn to the
//! half on the right of the wearer, as for the garment: the right end of the band at the centre
//! front, the left one at the centre back.
//!
//! # Casings
//!
//! The casing of an elastic (M11) is a waistband that does not open. It is longer on paper than the
//! border it stands on, which the elastic holds: the renderer reads both, and draws the gathers.
//!
//! # Cuffs
//!
//! A cuff (M10) is the same strip at the end of a sleeve, but it goes on along the axis of its ring
//! and not upright ([`BandHead::up`] is 0). The sleeve on the other side of the body has the mirror
//! image of it: its ring runs the other way, and what is at one end of the cuff is at the other.
//!
//! A wrist has a dozen vertices where a waist has sixty. The strip of a cuff is drawn on a smooth curve
//! through them, by columns of its own every [`FINE_MM`]: those of the ring come first and are only
//! read.
//!
//! Nothing is allocated once the buffers have grown.

use mou_pattern::band::{BandNotch, BandOrigin};
use mou_pattern::rings::{Place, RingEdge};
use mou_sim::mesh::SimMesh;

use super::bands::{BandSet, GarmentBand};
use super::trim::is_hem;
use crate::lines::CurveId;

/// How far from the end of the band its button is, mm: on the overlap, clear of the row of
/// stitches at the end. Must stay `BUTTON_AT` of `band.wgsl` (checked by `band_pixels.rs`).
pub const BUTTON_AT_MM: f64 = 20.0;
/// The same of a cuff, mm: the middle of what goes under. Must stay `CUFF_BUTTON_AT` of
/// `band.wgsl` (checked by `cuff_pixels.rs`).
pub const CUFF_BUTTON_AT_MM: f64 = 0.5 * mou_pattern::band::CUFF_OVERLAP_MM;
/// The most between two columns of a cuff, mm: the turn from one to the next is not seen.
pub const FINE_MM: f32 = 4.0;
/// How far from the overlap the band comes back to the thickness of one, mm.
const LIFT_END_MM: f64 = 12.0;
/// Distances from a joint of the band are told up to here, mm: `REACH_MM` of [`super::trim`].
const JOINT_REACH_MM: f64 = 64.0;

/// What [`BandColumn::cap`] is where the strip is whole.
pub const WHOLE: f32 = 0.0;

/// A line across the band, from the border up: the fields of `mou_render::BandColumn`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BandColumn {
    /// It stands between these two vertices of the garment.
    pub at: [u32; 2],
    /// How far between them.
    pub share: f32,
    /// How far along the band, mm.
    pub along: f32,
    /// How many layers of the band it lies on: from 0 to 1.
    pub lift: f32,
    /// [`WHOLE`], or an end of the strip, closed: -1 the left one, 1 the right one.
    pub cap: f32,
    /// 64 less the distance from the nearest seam of the band, mm; 0 for none near.
    pub joint: f32,
    /// Which column of the ring it is, from [`BandHead::first`] on; a fraction is between that
    /// one and the next.
    pub ring: f32,
}

/// A band: the fields of `mou_render::BandHead`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BandHead {
    /// Its columns: the first, and how many. Of a cuff the first `ring` are not drawn.
    pub columns: [u32; 2],
    /// Those of them that go once round the ring: the first, and how many.
    pub first: u32,
    pub ring: u32,
    pub height_mm: f32,
    /// 1 if it rises from the border, -1 if it hangs from it (the garment is above it); 0 for a
    /// cuff, which goes on from it along the axis of the ring.
    pub up: f32,
    /// Its button: the column of the ring before it and how far to the next; below 0 for none.
    pub button: f32,
    /// 0 if it does not open; 1 if its left end is above the other, -1 if its right end is.
    pub open: f32,
}

/// The bands of a garment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WornBands {
    pub columns: Vec<BandColumn>,
    pub heads: Vec<BandHead>,
    /// The line of each head.
    curves: Vec<CurveId>,
}

/// A piece of the garment as [`WornBands::write`] reads it, in the order of the seam table.
#[derive(Clone, Copy)]
pub struct BandedPiece<'a> {
    pub mesh: &'a SimMesh,
    /// Its first vertex in the garment, and that of its mirrored copy.
    pub first: u32,
    pub copy: Option<u32>,
    /// It is buttoned at the centre front.
    pub front: bool,
}

/// Which strip a band is worn as.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Worn {
    Waist,
    Cuff,
    /// The cuff of the same sleeve on the other side of the body.
    TwinCuff,
}

/// The edges of a ring, from the start of the strip sewn to it on and to its right: a strip that
/// goes on from the border, seen from outside with the garment under it.
pub(super) struct Border<'a> {
    edges: &'a [RingEdge],
    /// The first edge, and whether the strip runs against the ring.
    begin: usize,
    turned: bool,
    /// The edges are those of the other side of the body.
    twin: bool,
}

impl<'a> Border<'a> {
    /// `start`: the first notch of the strip.
    pub(super) fn new(edges: &'a [RingEdge], start: &BandNotch, twin: bool) -> Option<Self> {
        // The point the strip starts at is between two edges, the second on its right; across the
        // body its right is its left.
        let start: BandOrigin = start.origins[usize::from(!twin)];
        let first = edges.first()?;
        let is_start =
            |e: &RingEdge| (e.piece, e.edge, e.place) == (start.piece, start.edge, start.place);
        Some(Self {
            edges,
            begin: edges.iter().position(is_start)?,
            // As `mou_pattern::band` turns the ring.
            turned: first.reversed == (first.place.across() != twin),
            twin,
        })
    }

    /// The edges, and whether the strip runs along each from its end to its start.
    pub(super) fn edges(&self) -> impl Iterator<Item = (RingEdge, bool)> + '_ {
        let n = self.edges.len();
        (0..n).map(move |k| {
            let k = if self.turned { n - k } else { k };
            let e = self.edges[(self.begin + k) % n];
            let copy = e.place.copy != self.twin;
            let place = Place { copy, ..e.place };
            (RingEdge { place, ..e }, e.reversed != self.turned)
        })
    }
}

impl<'a> BandedPiece<'a> {
    /// The vertices of `e` in the mesh of the piece, from its start, and what to add to them for
    /// those of the garment.
    pub(super) fn line(&self, e: &RingEdge) -> Option<(&'a [u32], u32)> {
        let edge = e.edge as usize;
        let line = if e.place.half {
            self.mesh.mirrored_edge(edge)
        } else {
            self.mesh.edge(edge)
        };
        let base = if e.place.copy { self.copy? } else { self.first };
        (line.len() > 1).then_some((line, base))
    }
}

impl WornBands {
    /// Writes the bands, the cuffs and the casings of `set` that hold, on the garment made of the pieces
    /// `piece(k)`.
    pub fn write<'a>(&mut self, set: &BandSet, piece: impl Fn(usize) -> Option<BandedPiece<'a>>) {
        self.columns.clear();
        self.heads.clear();
        self.curves.clear();
        let bands = set.bands().iter().filter(|b| b.problem.is_none());
        let cuffs = set.held_cuffs().flat_map(|c| {
            let twin = c.pair().then_some((&c.band, Worn::TwinCuff));
            std::iter::once((&c.band, Worn::Cuff)).chain(twin)
        });
        let bands = bands.chain(set.casings());
        for (band, worn) in bands.map(|b| (b, Worn::Waist)).chain(cuffs) {
            let from = self.columns.len();
            if let Some(head) = self.lay(band, worn, &piece) {
                self.heads.push(head);
                self.curves.push(band.curve);
            } else {
                self.columns.truncate(from);
            }
        }
    }

    /// The heights as `set` has them now; whether any was another.
    pub fn set_heights(&mut self, set: &BandSet) -> bool {
        let mut changed = false;
        for (head, curve) in self.heads.iter_mut().zip(&self.curves) {
            let cuff = head.up == 0.0;
            // A line may have a waistband too, which finds the border taken.
            let bands = set.casings().chain(set.bands()).filter(|_| !cuff);
            let cuffs = set.cuffs().iter().map(|c| &c.band).filter(|_| cuff);
            let Some(band) = bands.chain(cuffs).find(|b| b.curve == *curve) else {
                continue;
            };
            let height = narrow(band.height_mm);
            changed |= head.height_mm.to_bits() != height.to_bits();
            head.height_mm = height;
        }
        changed
    }

    /// The columns of `band`; `None` if a piece of it is not there.
    fn lay<'a>(
        &mut self,
        band: &GarmentBand,
        worn: Worn,
        piece: &impl Fn(usize) -> Option<BandedPiece<'a>>,
    ) -> Option<BandHead> {
        let twin = worn == Worn::TwinCuff;
        let start = band.piece.notches.first()?;
        let border = Border::new(&band.edges, start, twin)?;
        let open = band.piece.overlap_mm > 0.0;
        let lap_mm = if twin {
            band.piece.overlap_mm - band.piece.lap_mm
        } else {
            band.piece.lap_mm
        };
        // With an overlap at the left end alone, over a fly, that one is under.
        let one_end = lap_mm > 0.0 && !band.piece.past_both();
        let right_above = one_end || lap_mm > 0.0 && piece(start.origins[1].piece as usize)?.front;
        let from = self.columns.len();
        if open {
            self.columns.push(BandColumn::default());
        }
        let mut first = self.columns.len();
        let (mut at_mm, mut hems, mut last) = (lap_mm, 0.0, None);
        for (e, backwards) in border.edges() {
            let p = piece(e.piece as usize)?;
            let (line, base) = p.line(&e)?;
            let (&end, before) = line.split_last()?;
            let end = base + if backwards { *line.first()? } else { end };
            let steps = before.len();
            if is_hem(p.mesh, e.edge as usize) {
                hems += e.sewn_mm;
            }
            // Vertex `i` of an edge is at the fraction `i / steps` of its length.
            for i in 0..steps {
                let v = base + line[if backwards { steps - i } else { i }];
                #[allow(clippy::cast_precision_loss)] // a few dozen
                let along = at_mm + e.sewn_mm * i as f64 / steps as f64;
                // The corner is that of both edges.
                let pair = if i == 0 { last.unwrap_or(v) } else { v };
                self.push(first, [pair, v], along);
            }
            last = Some(end);
            at_mm += e.sewn_mm;
        }
        let ring = small(self.columns.len() - first);
        self.columns[first].at[0] = last?;
        // Once round, and with an opening on under the start.
        let ring_mm = at_mm - lap_mm;
        let reach = ring_mm + if open { band.piece.overlap_mm } else { 0.0 };
        if lap_mm > 0.0 {
            first = self.lead_in(first, ring, ring_mm);
        }
        for k in 0..ring as usize {
            let again = self.columns[first + k];
            let along = f64::from(again.along) + ring_mm;
            self.columns.push(BandColumn {
                along: narrow(along),
                ..again
            });
            if along >= reach - 1e-3 {
                break;
            }
        }
        if let (true, &[.., before, last]) = (lap_mm > 0.0, &self.columns[..]) {
            let end = between(&before, &last, narrow(reach), ring);
            *self.columns.last_mut()? = end;
        }
        let laid = from + usize::from(open);
        self.finish(band, laid, open, right_above);
        if open {
            let cap = |c: BandColumn, cap| BandColumn { cap, ..c };
            self.columns[from] = cap(self.columns[laid], -1.0);
            let last = *self.columns.last()?;
            self.columns.push(cap(last, 1.0));
        }
        let button = if open {
            let at_mm = match worn {
                Worn::Waist => BUTTON_AT_MM,
                Worn::Cuff | Worn::TwinCuff => CUFF_BUTTON_AT_MM,
            };
            self.button(laid, ring, right_above, at_mm)
        } else {
            -1.0
        };
        if worn != Worn::Waist {
            self.refine(from, first, ring);
            first = from;
        }
        Some(BandHead {
            columns: [small(from), small(self.columns.len() - from)],
            first: small(first),
            ring,
            height_mm: narrow(band.height_mm),
            up: match worn {
                Worn::Waist if hems > 0.5 * ring_mm => -1.0,
                Worn::Waist => 1.0,
                Worn::Cuff | Worn::TwinCuff => 0.0,
            },
            button,
            open: match (open, right_above) {
                (false, _) => 0.0,
                (true, false) => 1.0,
                (true, true) => -1.0,
            },
        })
    }

    fn push(&mut self, first: usize, at: [u32; 2], along: f64) {
        #[allow(clippy::cast_precision_loss)] // a few hundred
        let ring = (self.columns.len() - first) as f32;
        self.columns.push(BandColumn {
            at,
            share: 0.5,
            along: narrow(along),
            ring,
            ..BandColumn::default()
        });
    }

    /// Puts before the ring, whose columns are the last ones from `first` on, those of its end
    /// that the band starts with: the first at 0 mm along the band. Where the ring is now.
    fn lead_in(&mut self, first: usize, ring: u32, ring_mm: f64) -> usize {
        let n = ring as usize;
        let back = |c: BandColumn| BandColumn {
            along: narrow(f64::from(c.along) - ring_mm),
            ..c
        };
        // The last one at 0 or before it: the strip starts between that and the next.
        let laid = &self.columns[first..];
        let Some(k) = laid.iter().rposition(|&c| back(c).along <= 0.0) else {
            return first;
        };
        let next = laid.get(k + 1).map_or(laid[0], |&c| back(c));
        let start = between(&back(laid[k]), &next, 0.0, ring);
        let more = n - k;
        self.columns
            .extend(std::iter::repeat_n(BandColumn::default(), more));
        self.columns.copy_within(first..first + n, first + more);
        self.columns[first] = start;
        for i in 1..more {
            self.columns[first + i] = back(self.columns[first + n + i]);
        }
        first + more
    }

    /// The layers under every column from `first` on, and its distance from the joints.
    fn finish(&mut self, band: &GarmentBand, first: usize, open: bool, right_above: bool) {
        let columns = &mut self.columns[first..];
        let end = columns.last().map_or(0.0, |c| f64::from(c.along));
        for c in columns.iter_mut() {
            let along = f64::from(c.along);
            let from_end = if right_above { end - along } else { along };
            let past = from_end - band.piece.overlap_mm;
            if open {
                c.lift = narrow((1.0 - past / LIFT_END_MM).clamp(0.0, 1.0));
            }
        }
        // A closed band has a seam where it starts, which is also where it ends.
        let ends = (!open).then_some([0.0, band.piece.ring_mm]);
        let inner = band
            .piece
            .parts
            .iter()
            .map(|p| p.from_mm)
            .filter(|&s| s > 0.0);
        for joint in inner.chain(ends.into_iter().flatten()) {
            // On the nearest column, so that what is between two of them is right.
            let off = |c: &BandColumn| (f64::from(c.along) - joint).abs();
            let nearest = columns.iter().min_by(|a, b| off(a).total_cmp(&off(b)));
            let Some(joint) = nearest.map(|c| c.along) else {
                continue;
            };
            for c in columns.iter_mut() {
                c.joint = c
                    .joint
                    .max(narrow(JOINT_REACH_MM) - (c.along - joint).abs());
            }
        }
    }

    /// Puts in place of the columns from `from` on those of the ring, which starts at `first`, and then
    /// the same strip in steps of [`FINE_MM`] at the most.
    fn refine(&mut self, from: usize, first: usize, ring: u32) {
        let end = self.columns.len();
        self.columns
            .extend_from_within(first..first + ring as usize);
        for k in from + 1..end {
            let (a, b) = (self.columns[k - 1], self.columns[k]);
            self.columns.push(a);
            let mut along = a.along + FINE_MM;
            while along < b.along - 0.25 * FINE_MM {
                let t = (along - a.along) / (b.along - a.along);
                self.columns.push(BandColumn {
                    lift: a.lift + t * (b.lift - a.lift),
                    joint: a.joint + t * (b.joint - a.joint),
                    ..between(&a, &b, along, ring)
                });
                along += FINE_MM;
            }
        }
        self.columns.extend_from_within(end - 1..end);
        self.columns.drain(from..end);
    }

    /// Where the button is, as [`BandHead::button`]: `at_mm` from the end above.
    fn button(&self, first: usize, ring: u32, right_above: bool, at_mm: f64) -> f32 {
        let columns = &self.columns[first..];
        let mut at = narrow(at_mm);
        if let (true, Some(last)) = (right_above, columns.last()) {
            at = last.along - at;
        }
        columns
            .windows(2)
            .find(|w| w[1].along >= at)
            .map_or(-1.0, |w| between(&w[0], &w[1], at, ring).ring)
    }
}

/// The column `along` mm along the band between `a` and `b`, one after the other on a ring of
/// `ring`.
fn between(a: &BandColumn, b: &BandColumn, along: f32, ring: u32) -> BandColumn {
    let t = ((along - a.along) / (b.along - a.along).max(1e-3)).clamp(0.0, 0.999);
    #[allow(clippy::cast_precision_loss)] // a few hundred
    let next = if b.ring > a.ring { b.ring } else { ring as f32 };
    BandColumn {
        along,
        ring: a.ring + t * (next - a.ring),
        ..*a
    }
}

#[allow(clippy::cast_possible_truncation)] // f64 → f32 is the point
fn narrow(x: f64) -> f32 {
    x as f32
}

/// A count of columns: never near 2^32.
fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
