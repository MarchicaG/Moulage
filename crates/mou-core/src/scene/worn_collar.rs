//! The shirt collar on the garment as worn (M10, `docs/plans/M10-colletto.md` §3): the stand, the
//! fall and the button, strips of the renderer alone on the neckline. The solver never sees them.
//!
//! # What the renderer gets
//!
//! Everything is said by points of the garment, each on one of its triangles ([`CollarPoint`]):
//! where they are is read on the GPU, from the buffers of the solver. This module knows only the
//! flat pieces.
//!
//! - The **ring**: the border the stand is sewn to, a point per vertex, once round to the right
//!   from the centre front.
//! - The **guides** ([`CollarGuide`]): lines across the fall, every [`GUIDE_MM`]. Each says where on
//!   the ring it turns over the stand, how deep the fall is there, and the way it takes on the cloth
//!   of the garment: [`WAY_POINTS`] points from the neckline on. How far down that way it gets
//!   is found by the shader, which has the shape of the neck.
//! - The **columns** ([`CollarColumn`]): the lines drawn, of the stand and then of the fall, between
//!   two points of the ring or two guides.
//!
//! # Where the fall lies
//!
//! A fall is not free to go straight down from every point of the neck. It is a flat piece of stiff
//! cloth, and so is the garment under it: what lies on what must be as long. The garment is longer
//! round the shoulders than at the neck, and the fall is less so (its outer edge is cut shorter on
//! purpose), so its lines lean from the front towards the shoulders: that is what
//! spreads the two points apart. [`Lay::lean`] finds by how much from the two flat shapes alone: from the centre
//! back, where nothing leans, it goes round the outer edge of the fall and puts it down on the garment
//! length for length.
//!
//! # Which end is above
//!
//! The right one of the wearer, as at a buttoned centre: the stand goes past the centre front by the
//! lap at both ends, and its right end lies over the left one and under the left half of the fall.
//!
//! Nothing is allocated once the buffers have grown.

use glam::DVec2;
use mou_pattern::band::BandPiece;
use mou_pattern::collar::{COLLAR_HOLE_EASE_MM, COLLAR_HOLE_PAST_MM, CollarPiece, STAND_MM};
use mou_pattern::rings::RingEdge;

use super::worn_band::{BandedPiece, Border};

/// From one guide to the next along the neck edge of the fall, at most, mm: about a step of the
/// lattice of the garment, whose points they are laid on.
pub const GUIDE_MM: f64 = 14.0;
/// The points of the way of a guide on the garment, the first on the neckline.
pub const WAY_POINTS: u32 = 8;
/// From one column to the next at most, mm.
const COLUMN_MM: f64 = 4.0;
/// The columns past each centre front, round the corner of the stand.
const CORNER_STEPS: u32 = 10;
/// Over how much of its length the stand comes down from the end under it, mm.
const LIFT_END_MM: f64 = 24.0;
/// The parts a guide is divided in to find how it leans.
const LEAN_STEPS: u32 = 4;
/// How much further than the outer edge is expected its way goes on, as a share.
const WAY_PAST: f64 = 1.35;
/// The part of the depth of the fall that goes in the turn over the stand, mm.
const TURN_MM: f64 = 5.0;
/// The angle between the stand and the garment below it, in the cross section: at the centre front, at
/// the shoulders and at the centre back, radians. Only where the outer edge is looked for on the flat
/// garment depends on it, a few mm; where it is on the body the shader finds.
const OPENS: [f64; 3] = [2.6, 2.0, 2.4];
/// How far from the end of an edge of the neckline the way into the garment is no longer that of the
/// edge that meets it there, mm.
const CORNER_MM: f64 = 30.0;
/// Triangles further than this from the neckline are not looked at, mm.
const NEAR_MM: f64 = 90.0;

/// A point of the garment: the fields of `mou_render::CollarPoint`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CollarPoint {
    /// Three of its vertices, and how much of each: together 1.
    pub at: [u32; 3],
    pub share: [f32; 3],
}

/// A line across the fall: the fields of `mou_render::CollarGuide`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CollarGuide {
    /// Where it turns over the stand: a point of the ring from [`CollarHead::ring`] on and how
    /// far to the next. It grows from the left front to the right one.
    pub ring: f32,
    /// How many layers of the stand are under the one it is sewn to: from 0 to 1.
    pub base: f32,
    /// How many layers lie between its two sides at the turn, its own among them.
    pub wide: f32,
    /// How deep the fall is, mm.
    pub deep_mm: f32,
    /// Where its two ends are on the flat fall, mm: weft and warp.
    pub rest: [f32; 4],
    /// How far they are from the front edge, mm.
    pub from_front_mm: [f32; 2],
    /// The first of its [`WAY_POINTS`] points.
    pub way: u32,
}

/// A line drawn: the fields of `mou_render::CollarColumn`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CollarColumn {
    /// On the stand, a point of the ring from [`CollarHead::ring`] on and how far to the next; on
    /// the fall a guide, the same way.
    pub at: f32,
    /// How far along the piece, mm.
    pub along_mm: f32,
    /// How high the stand is there, mm; nothing on the fall.
    pub tall_mm: f32,
    /// How many layers of the stand it lies on: from 0 to 1.
    pub lift: f32,
    /// 0, or an end of the strip, closed: -1 the left one, 1 the right one.
    pub cap: f32,
    /// The collar it is of.
    pub head: u32,
    /// 1 for the last of its strip.
    pub last: u32,
}

/// A collar: the fields of `mou_render::CollarHead`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CollarHead {
    /// The points of its ring: the first, and how many.
    pub ring: [u32; 2],
    /// Its guides: the first, and how many.
    pub guides: [u32; 2],
    pub stand_mm: f32,
    /// Its button is on the centre front: how wide, mm; 0 for none.
    pub button_mm: f32,
    /// The buttonhole, on the stand: how far along the left end of it is and how long it is, mm.
    pub hole_mm: [f32; 2],
    /// How long the stand is, and what it has past each centre front, mm.
    pub len_mm: f32,
    pub lap_mm: f32,
}

/// The collars of a garment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WornCollars {
    pub points: Vec<CollarPoint>,
    pub guides: Vec<CollarGuide>,
    /// Those of the stands, then, from `falls` on, those of the falls.
    pub columns: Vec<CollarColumn>,
    pub falls: u32,
    pub heads: Vec<CollarHead>,
}

/// A collar on its neckline, as [`CollarWork::write`] reads it.
#[derive(Clone, Copy)]
pub struct CollarOn<'a> {
    /// The free edges of the neckline, round the ring: pieces by their index in the seam table.
    pub edges: &'a [RingEdge],
    /// The strip of the neckline, that starts at the centre front, and the two pieces made of it.
    pub band: &'a BandPiece,
    pub shape: &'a CollarPiece,
    /// Width of the button of the stand, mm.
    pub button_mm: Option<f64>,
}

/// An edge of the neckline on its flat piece.
struct Side<'a> {
    piece: BandedPiece<'a>,
    line: &'a [u32],
    base: u32,
    backwards: bool,
    /// Where it starts on the neckline and how long it is there, mm.
    from_mm: f64,
    sewn_mm: f64,
    /// 1 or -1: the garment is on the left of the line in the frame of the flat piece, or on its
    /// right.
    inside: f64,
    /// The way into the garment at its two ends: along the edges of the piece that start there, so that
    /// it is the same way on the piece sewn to that edge.
    ends: [DVec2; 2],
    /// The triangles near it, in [`CollarWork::near`].
    near: [usize; 2],
}

/// Buffers of [`CollarWork::write`], kept from one garment to the next.
#[derive(Debug, Default)]
pub struct CollarWork {
    near: Vec<[u32; 3]>,
    /// Per guide of the half being laid, how far down the garment its outer edge is and where on the
    /// neckline, mm.
    ends: Vec<[f64; 2]>,
}

impl CollarWork {
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes into `out` the `collars` on the garment made of the pieces `piece(k)`. One whose pieces
    /// are not all there is left out.
    pub fn write<'a, 'c>(
        &mut self,
        collars: impl Iterator<Item = CollarOn<'c>>,
        piece: impl Fn(usize) -> Option<BandedPiece<'a>>,
        out: &mut WornCollars,
    ) {
        out.points.clear();
        out.guides.clear();
        out.columns.clear();
        out.heads.clear();
        for on in collars {
            let (points, guides) = (out.points.len(), out.guides.len());
            if self.lay(&on, &piece, out).is_none() {
                out.points.truncate(points);
                out.guides.truncate(guides);
            }
        }
        out.falls = small(out.columns.len());
        for k in 0..out.heads.len() {
            fall_columns(k, out);
        }
    }

    /// The ring, the guides and the head of a collar. `None`: it cannot be laid.
    fn lay<'a>(
        &mut self,
        on: &CollarOn<'_>,
        piece: &impl Fn(usize) -> Option<BandedPiece<'a>>,
        out: &mut WornCollars,
    ) -> Option<()> {
        let border = Border::new(on.edges, on.band.notches.first()?, false)?;
        let first = out.points.len();
        self.near.clear();
        // A neckline has a few edges; those of a garment in many gores still fit.
        let mut sides: [Option<Side<'a>>; 16] = [const { None }; 16];
        let (mut from_mm, mut last) = (0.0, None);
        for (k, (e, backwards)) in border.edges().enumerate() {
            let p = piece(e.piece as usize)?;
            let (line, base) = p.line(&e)?;
            let near = self.gather(p, line);
            let side = Side {
                ends: ends(p, &e, backwards),
                inside: inside(p, line)? * if backwards { -1.0 } else { 1.0 },
                piece: p,
                line,
                base,
                backwards,
                from_mm,
                sewn_mm: e.sewn_mm,
                near,
            };
            for i in 0..line.len() - 1 {
                let v = side.vertex(i);
                // The corner is that of both edges.
                let pair = if i == 0 { last.unwrap_or(v) } else { v };
                out.points.push(middle(pair, v));
            }
            last = Some(side.vertex(line.len() - 1));
            from_mm += e.sewn_mm;
            *sides.get_mut(k)? = Some(side);
        }
        let ring = out.points.len() - first;
        out.points.get_mut(first)?.at[0] = last?;
        let lay = Lay {
            sides: &sides,
            ring_mm: from_mm,
        };
        let top = on.shape.top_mm();
        if ring < 3 || top <= 0.0 {
            return None;
        }
        let guides = out.guides.len();
        self.guides(on, &lay, out)?;
        let hole = on.button_mm.map(|mm| {
            // On the end above, the right one: from beyond the centre inwards.
            let centre = lay.ring_mm + on.band.lap_mm;
            [centre - mm, mm + COLLAR_HOLE_EASE_MM].map(narrow)
        });
        // As far beyond the centre as it is longer than the button.
        debug_assert!((COLLAR_HOLE_PAST_MM - COLLAR_HOLE_EASE_MM).abs() < 1e-9);
        stand_columns(on, &lay, small(out.heads.len()), &mut out.columns);
        out.heads.push(CollarHead {
            ring: [small(first), small(ring)],
            guides: [small(guides), small(out.guides.len() - guides)],
            stand_mm: narrow(STAND_MM),
            button_mm: on.button_mm.map_or(0.0, narrow),
            hole_mm: hole.unwrap_or_default(),
            len_mm: narrow(lay.ring_mm + 2.0 * on.band.lap_mm),
            lap_mm: narrow(on.band.lap_mm),
        });
        Some(())
    }

    /// The triangles of `piece` near its edge `line`.
    fn gather(&mut self, piece: BandedPiece<'_>, line: &[u32]) -> [usize; 2] {
        let rest = &piece.mesh.rest;
        let from = self.near.len();
        let of = piece.mesh.triangles.iter().filter(|t| {
            let p = rest[t[0] as usize];
            let mut on = line.iter().map(|&v| rest[v as usize]);
            on.any(|q| p.distance_squared(q) < NEAR_MM * NEAR_MM)
        });
        self.near.extend(of);
        [from, self.near.len()]
    }

    fn guides(
        &mut self,
        on: &CollarOn<'_>,
        lay: &Lay<'_, '_>,
        out: &mut WornCollars,
    ) -> Option<()> {
        let (shape, lap) = (on.shape, on.band.lap_mm);
        let top = shape.top_mm();
        // As many in the two halves: one is at the centre back.
        let half = count(0.5 * top / GUIDE_MM);
        let step = 0.5 * top / f64::from(half);
        let first = out.guides.len();
        for k in 0..=2 * half {
            let along = step * f64::from(k);
            let right = k > half;
            let line = shape.ruling(along);
            let at_mm = if right {
                lay.ring_mm - line.sewn_mm
            } else {
                line.sewn_mm
            };
            // Past the centre front the right end of the stand is between the left one and
            // the left half of the fall; the right half is sewn to that end.
            let over = lift(at_mm + lap, lap);
            let under = lift(lay.ring_mm - at_mm + lap, lap);
            let [base, between] = if right { [under, 0.0] } else { [0.0, over] };
            out.guides.push(CollarGuide {
                ring: lay.node(at_mm),
                base: narrow(base),
                wide: narrow(3.0 + between),
                deep_mm: narrow(line.neck.distance(line.outer)),
                rest: [line.neck.x, line.neck.y, line.outer.x, line.outer.y].map(narrow),
                from_front_mm: line.from_front_mm.map(narrow),
                way: 0,
            });
        }
        for right in [false, true] {
            lay.lean(shape, half, right, &mut self.ends);
            for (k, &[down, end]) in self.ends.iter().enumerate() {
                if right && k == 0 {
                    // The centre back is that of the left half.
                    continue;
                }
                let g = half as usize;
                let g = if right { g + k } else { g - k };
                let along = step * f64::from(small(g));
                let sewn = shape.ruling(along).sewn_mm;
                let start = if right { lay.ring_mm - sewn } else { sewn };
                out.guides.get_mut(first + g)?.way = small(out.points.len());
                for i in 0..WAY_POINTS {
                    let part = WAY_PAST * f64::from(i) / f64::from(WAY_POINTS - 1);
                    let at = start + (end - start) * part;
                    out.points.push(lay.on(at, down * part, &self.near)?);
                }
            }
        }
        Some(())
    }
}

/// The neckline on the flat pieces.
struct Lay<'a, 's> {
    sides: &'s [Option<Side<'a>>],
    ring_mm: f64,
}

impl Side<'_> {
    /// Vertex `i` of the edge as the neckline runs, in the mesh of the piece.
    fn own(&self, i: usize) -> u32 {
        let n = self.line.len();
        self.line[if self.backwards { n - 1 - i } else { i }]
    }

    /// The same in the garment.
    fn vertex(&self, i: usize) -> u32 {
        self.base + self.own(i)
    }

    fn rest(&self, i: usize) -> DVec2 {
        self.piece.mesh.rest[self.own(i) as usize]
    }

    /// The way the edge goes at vertex `i`, over the two segments there.
    fn along(&self, i: usize) -> DVec2 {
        let last = self.line.len() - 1;
        (self.rest((i + 1).min(last)) - self.rest(i.saturating_sub(1))).normalize_or_zero()
    }

    /// The point `down` mm into the garment square to the edge, from the place `at_mm` of the
    /// neckline, on the flat piece.
    fn point(&self, at_mm: f64, down: f64) -> DVec2 {
        let segments = self.line.len() - 1;
        #[allow(clippy::cast_precision_loss)] // a few dozen
        let place = (at_mm - self.from_mm) / self.sewn_mm * segments as f64;
        let place = place.max(0.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // in range
        let i = (place as usize).min(segments - 1);
        #[allow(clippy::cast_precision_loss)]
        let t = (place - i as f64).clamp(0.0, 1.0);
        let along = self.along(i).lerp(self.along(i + 1), t);
        let on = self.rest(i).lerp(self.rest(i + 1), t);
        let mut way = along.normalize_or_zero().perp() * self.inside;
        let off = at_mm - self.from_mm;
        for (end, off) in self.ends.iter().zip([off, self.sewn_mm - off]) {
            way = way.lerp(*end, 1.0 - smooth(off / CORNER_MM));
        }
        on + way.normalize_or_zero() * down
    }
}

impl Lay<'_, '_> {
    fn side(&self, at_mm: f64) -> Option<&Side<'_>> {
        let mut of = self.sides.iter().flatten();
        let last = of.clone().last();
        of.find(|s| at_mm < s.from_mm + s.sewn_mm).or(last)
    }

    /// Where the place `at_mm` of the neckline is on the points of the ring: the one before it and how
    /// far to the next. Below 0 before the centre front, above their number after it.
    fn node(&self, at_mm: f64) -> f32 {
        let sides = || self.sides.iter().flatten();
        let steps = |s: &Side<'_>| f64::from(small(s.line.len() - 1));
        let turns = (at_mm / self.ring_mm).floor();
        let at_mm = at_mm - turns * self.ring_mm;
        let mut before = turns * sides().map(steps).sum::<f64>();
        for s in sides() {
            if at_mm < s.from_mm + s.sewn_mm {
                before += (at_mm - s.from_mm) / s.sewn_mm * steps(s);
                break;
            }
            before += steps(s);
        }
        narrow(before)
    }

    /// How long the line `down` mm below the neckline is there, over the length of the neckline.
    fn wider(&self, at_mm: f64, down: f64) -> f64 {
        const REACH_MM: f64 = 4.0;
        let Some(side) = self.side(at_mm) else {
            return 1.0;
        };
        let ends = [at_mm - REACH_MM, at_mm + REACH_MM]
            .map(|a| a.clamp(side.from_mm, side.from_mm + side.sewn_mm));
        let [a, b] = ends.map(|a| side.point(a, down));
        a.distance(b) / (ends[1] - ends[0]).max(1e-6)
    }

    /// The point of the garment `down` mm below the place `at_mm` of the neckline; the nearest,
    /// beyond the piece.
    fn on(&self, at_mm: f64, down: f64, near: &[[u32; 3]]) -> Option<CollarPoint> {
        let side = self.side(at_mm)?;
        let p = side.point(at_mm, down);
        let rest = &side.piece.mesh.rest;
        let mut best: Option<(f64, [u32; 3], [f64; 3])> = None;
        for t in near.get(side.near[0]..side.near[1])? {
            let (share, off) = nearest(t.map(|v| rest[v as usize]), p);
            if best.is_none_or(|b| off < b.0) {
                best = Some((off, *t, share));
                if off == 0.0 {
                    break;
                }
            }
        }
        let (_, t, share) = best?;
        Some(CollarPoint {
            at: t.map(|v| side.base + v),
            share: share.map(narrow),
        })
    }

    /// Writes into `ends`, from the centre back to the front of a half of `half` guides, how far down
    /// the garment the outer edge of the fall is and under which place of the neckline, mm: the edge
    /// is laid on the garment length for length. See the [module docs](self).
    fn lean(&self, shape: &CollarPiece, half: u32, right: bool, ends: &mut Vec<[f64; 2]>) {
        let middle = 0.5 * shape.top_mm();
        let step = middle / f64::from(half * LEAN_STEPS);
        let place = |k: u32| {
            let off = step * f64::from(k);
            shape.ruling(if right { middle + off } else { middle - off })
        };
        // How far down: the triangle of the stand, the fall and the garment.
        let down = |k: u32| {
            let line = place(k);
            let deep = line.neck.distance(line.outer) - TURN_MM;
            let part = line.sewn_mm / (0.5 * self.ring_mm);
            let opens = if part < 0.5 {
                OPENS[0] + (OPENS[1] - OPENS[0]) * smooth(2.0 * part)
            } else {
                OPENS[1] + (OPENS[2] - OPENS[1]) * smooth(2.0 * part - 1.0)
            };
            let across = STAND_MM * opens.sin();
            (STAND_MM * opens.cos() + (deep * deep - across * across).max(0.0).sqrt()).max(4.0)
        };
        ends.clear();
        let way = if right { 1.0 } else { -1.0 };
        let mut at = 0.5 * self.ring_mm;
        let (mut line, mut deep) = (place(0), down(0));
        ends.push([deep, at]);
        for k in 1..=half * LEAN_STEPS {
            let (next, below) = (place(k), down(k));
            let long = next.outer.distance(line.outer);
            let fallen = below - deep;
            let across = (long * long - fallen * fallen).max(0.0).sqrt();
            at += way * across / self.wider(at, f64::midpoint(deep, below)).max(0.5);
            (line, deep) = (next, below);
            if k % LEAN_STEPS == 0 {
                ends.push([deep, at.clamp(0.0, self.ring_mm)]);
            }
        }
    }
}

/// The columns of the stand of `on`, that is to be collar `head`.
fn stand_columns(on: &CollarOn<'_>, lay: &Lay<'_, '_>, head: u32, out: &mut Vec<CollarColumn>) {
    let lap = on.band.lap_mm;
    let len = lay.ring_mm + 2.0 * lap;
    let steps = count(len / COLUMN_MM);
    let from = out.len();
    let mut push = |along: f64| {
        out.push(CollarColumn {
            at: lay.node(along - lap),
            along_mm: narrow(along),
            tall_mm: narrow(on.shape.stand_at(along.min(len - along))),
            lift: narrow(lift(len - along, lap)),
            head,
            ..CollarColumn::default()
        });
    };
    // The corners are round: more of them there.
    let ends = || (0..CORNER_STEPS).filter(|_| lap > 0.0);
    for i in ends() {
        push(lap * f64::from(i) / f64::from(CORNER_STEPS));
    }
    for i in 0..=steps {
        push(lap + lay.ring_mm * f64::from(i) / f64::from(steps));
    }
    for i in ends().rev() {
        push(len - lap * f64::from(i) / f64::from(CORNER_STEPS));
    }
    close(from, out);
}

/// The columns of the fall of collar `k`.
fn fall_columns(k: usize, out: &mut WornCollars) {
    let head = out.heads[k];
    let guides = &out.guides[head.guides[0] as usize..][..head.guides[1] as usize];
    let (Some(a), Some(b)) = (guides.first(), guides.last()) else {
        return;
    };
    let len = f64::from(b.rest[0] - a.rest[0]);
    let spans = head.guides[1] - 1;
    let each = count(len / f64::from(spans) / COLUMN_MM);
    let from = out.columns.len();
    for i in 0..=spans * each {
        let at = f64::from(i) / f64::from(each);
        out.columns.push(CollarColumn {
            at: narrow(at),
            along_mm: narrow(len * at / f64::from(spans)),
            head: small(k),
            ..CollarColumn::default()
        });
    }
    close(from, &mut out.columns);
}

/// Closes the two ends of the strip whose columns start at `from`.
fn close(from: usize, columns: &mut Vec<CollarColumn>) {
    let Some(&first) = columns.get(from) else {
        return;
    };
    columns.insert(from, CollarColumn { cap: -1.0, ..first });
    if let Some(&last) = columns.last() {
        columns.push(CollarColumn {
            cap: 1.0,
            last: 1,
            ..last
        });
    }
}

/// How many layers are under the stand `from_end` mm from the end that lies over the other.
fn lift(from_end: f64, lap: f64) -> f64 {
    if lap <= 0.0 {
        return 0.0;
    }
    1.0 - smooth((from_end - 2.0 * lap) / LIFT_END_MM)
}

/// From 0 to 1, level at both ends.
fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The way each edge that meets `e` at an end goes from there, as the neckline runs.
fn ends(piece: BandedPiece<'_>, e: &RingEdge, backwards: bool) -> [DVec2; 2] {
    // A few steps of the edge: its first one can be short.
    const STEPS: usize = 3;
    let mesh = piece.mesh;
    let (n, edge) = (mesh.edges as usize, e.edge as usize);
    let line = |k: usize| {
        if e.place.half {
            mesh.mirrored_edge(k % n)
        } else {
            mesh.edge(k % n)
        }
    };
    let (before, after) = (line(edge + n - 1), line(edge + 1));
    if before.is_empty() || after.is_empty() {
        return [DVec2::ZERO; 2];
    }
    let way = |from: Option<&u32>, to: Option<&u32>| match (from, to) {
        (Some(&a), Some(&b)) => (mesh.rest[b as usize] - mesh.rest[a as usize]).normalize_or_zero(),
        _ => DVec2::ZERO,
    };
    let start = way(
        before.last(),
        before.iter().nth_back(STEPS.min(before.len() - 1)),
    );
    let end = way(after.first(), after.get(STEPS.min(after.len() - 1)));
    if backwards {
        [end, start]
    } else {
        [start, end]
    }
}

/// 1 if the piece is on the left of its edge `line` in its flat frame, -1 on the right.
fn inside(piece: BandedPiece<'_>, line: &[u32]) -> Option<f64> {
    let &[a, b, ..] = line else { return None };
    let has = |t: &&[u32; 3]| t.contains(&a) && t.contains(&b);
    let t = piece.mesh.triangles.iter().find(has)?;
    let c = *t.iter().find(|&&v| v != a && v != b)?;
    let [a, b, c] = [a, b, c].map(|v| piece.mesh.rest[v as usize]);
    Some((b - a).perp_dot(c - a).signum())
}

/// The shares of the corners of a triangle at the point of it nearest to `p`, and how far that is.
fn nearest(corners: [DVec2; 3], p: DVec2) -> ([f64; 3], f64) {
    let [a, ab, ac] = [corners[0], corners[1] - corners[0], corners[2] - corners[0]];
    let area = ab.perp_dot(ac);
    if area.abs() < 1e-9 {
        return ([1.0, 0.0, 0.0], f64::INFINITY);
    }
    let [second, third] = [(p - a).perp_dot(ac) / area, ab.perp_dot(p - a) / area];
    let inner = [1.0 - second - third, second, third];
    if inner.iter().all(|&s| s >= 0.0) {
        return (inner, 0.0);
    }
    // Outside, on the nearest of its sides.
    let mut best = ([1.0, 0.0, 0.0], f64::INFINITY);
    for k in 0..3 {
        let (from, to) = (corners[k], corners[(k + 1) % 3]);
        let way = to - from;
        let t = ((p - from).dot(way) / way.length_squared()).clamp(0.0, 1.0);
        let off = p.distance(from + way * t);
        if off < best.1 {
            best = ([0.0; 3], off);
            best.0[k] = 1.0 - t;
            best.0[(k + 1) % 3] = t;
        }
    }
    best
}

fn middle(a: u32, b: u32) -> CollarPoint {
    CollarPoint {
        at: [a, b, b],
        share: [0.5, 0.5, 0.0],
    }
}

/// How many steps `x` is, rounded up: at least 1.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few hundred
fn count(x: f64) -> u32 {
    x.ceil().clamp(1.0, 1e4) as u32
}

#[allow(clippy::cast_possible_truncation)] // f64 → f32 is the point
fn narrow(x: f64) -> f32 {
    x as f32
}

fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
