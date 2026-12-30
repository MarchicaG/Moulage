//! The flounce of the garment as worn (M8, `docs/plans/M8-volant.md`, T7): its rings as pieces of
//! cloth, what each is sewn to, and where they start.
//!
//! The rings are those of the pattern ([`super::flounces::FlounceSet::held`]): the same radius, depth
//! and line, but for two things that only the cloth needs.
//!
//! - **Where the rings are joined.** The inner edge has a vertex for each of the garment along the
//!   line, so a joint goes to the nearest one: at most half a step of the mesh away. One ring turns
//!   by a little more, the next by a little less ([`FlouncePiece::joined_at`]).
//! - **The step inside.** The garment has the step of the product everywhere; a flounce has the same
//!   while the whole garment weighs no more than [`LOAD_WANTED`] on the solver ([`load`]), and one
//!   that weighs more has a coarser lattice, up to [`FLOUNCE_STEP_MAX_MM`]. The inner edge keeps the
//!   vertices of the garment. Over [`LOAD_MOST`] all the same it is not worn
//!   ([`FlounceLeftOut::TooLarge`]): the garment is worn without it, and the pattern has it still.
//!
//! # What a flounce costs
//!
//! Hardly any dispatch: the garment has the colours it has without, one of the links more if the flounce
//! hangs in a seam, and three dispatches at the end of a step. A vertex of a flounce costs
//! what [`FLOUNCE_VERTEX_COST`] vertices of a garment do, all of it in the contact of cloth on cloth:
//! at the pose the waves lie one on the other, and on the wheel skirt at 44 a vertex of the flounce has
//! 34 edges near its own where one of the skirt has 18. The time of `sim.solve` at the 95th
//! percentile of a fall, two steps a frame, on twenty garments with a flounce and without (Apple M6, the
//! least of five to eight runs for every frame) is within 0.3 ms, root mean square, of
//! `3.6 ms + 0.64 ms · load / 1000`.
//!
//! # Where it is sewn
//!
//! On a border, to the border; in a seam to one of its two sides, that of the piece the pattern
//! bastes it on ([`GarmentFlounce::host`]). The rings are sewn to each other along their cuts.
//!
//! # Where it starts
//!
//! From the garment as posed, after its pieces ([`mou_sim::flounce`]):
//!
//! - in a seam it stands out of the garment, leaning [`FLOUNCE_LEAN_DEG`] over the other piece;
//! - on a border with the cloth above it, a hem, it goes on beyond it;
//! - at a waist it stands out as in a seam and falls over the garment;
//! - round a neckline or an armhole it is laid down over the garment from the start
//!   ([`FLOUNCE_LAID_DEG`]). Standing, the neck or the arm is in its way, and it is caught between the
//!   arm and the side: of the armholes of the reference garments none came to rest clean at 44 or 54,
//!   and laid down all do that start clear.
//!
//! A pose that crosses the garment or itself is given up for the next that could do
//! ([`WornFlounce::other_pose`]). With none left the flounce is not worn
//! ([`FlounceLeftOut::Crossing`]): what starts on the wrong side of a layer stays there.
//!
//! # Where it ends
//!
//! A clear start does not make a clear end: a flounce between two legs goes through the other, and one of
//! 150 mm three times as long did through itself round one size of the wheel skirt in seven; neither its
//! depth, its fullness nor its edge tell that size from the others. So the frame loop looks at the
//! flounce once, at the first rest, before the garment is said to be still, and one that crosses the
//! cloth, or that never came to rest, is taken off ([`FlounceLeftOut::Tangled`]): the garment falls
//! again without it.

use glam::{DVec2, DVec3, Vec3};
use mou_pattern::flounce::{FlounceOrigin, FlouncePiece};
use mou_pattern::outline::PatternPiece;
use mou_pattern::rings::Place;
use mou_sim::flounce::{
    Beside, FlounceInput3, FlouncePose, FlounceStats, FlounceWorkspace, leave, place_flounce,
};
use mou_sim::mesh::{SimMesh, segments};
use mou_sim::place::{PlaceError, Placed};
use mou_sim::sdf::SdfGrid;
use mou_sim::sew::Attach;

use super::flounces::GarmentFlounce;
use super::trim::Sewn;
use crate::update::FlounceLeftOut;

/// How many vertices of the garment a vertex of its flounce costs: see [the module](self).
pub const FLOUNCE_VERTEX_COST: f64 = 2.5;

/// The lattice of a flounce is made coarser while the garment weighs more than this ([`load`]): 7.7 ms
/// a frame, under the 8 of the budget of the simulation.
pub const LOAD_WANTED: f64 = 6400.0;

/// The most a garment with a flounce weighs ([`load`]). The rule: with a flounce a garment costs no more
/// than the trousers at 54 do without one, and the hem of the dress has the plain flounce, 80 mm and twice
/// as long, at every size. The 8 ms of the budget are of the dress at 44 without a flounce, and stay.
///
/// Measured in one quiet run, `sim.solve` at the 95th percentile of the fall, two steps a frame, ms:
///
/// - without a flounce: dress at 44 6.9, trousers at 54 9.25, overalls at 54 9.2 to 9.4; the long dress,
///   10.6 at 38 and 11.4 at 54, is not the measure;
/// - the hem of the dress, from 38 to 54 (load 7360 to 8981): 8.8, 8.7, 8.3, 8.3, 7.8, 8.0, 8.1, 8.0, 9.0;
/// - just over the limit, the wheel skirt with 120 mm three times as long: 9.7 at 9168, 10.4 at 9277; with
///   150 mm 10.8 at 9267 and 9.6 at 9954; the long dress at 38, 11.6 at 9915.
///
/// The load does not know where the cloth lies on itself, and a few under the limit cost more than the
/// trousers: the neckline of the overalls at 54 11.0 (load 7765), the armhole of the dress at 54 10.3
/// (7191), the hems of the trousers at 54 9.7 (6391). No limit that keeps the dress hem leaves them out.
///
/// A lattice coarser than [`FLOUNCE_STEP_MAX_MM`] does not help: its triangles make the cells of the contact
/// larger, and at 24 mm the hem of the dress at 54 took 9.5 instead of 8.9.
pub const LOAD_MOST: f64 = 9_000.0;

/// The coarsest lattice of a flounce worn, mm. A flounce 80 mm deep and twice as long at the hem of the
/// wheel skirt and of the straight one has as many waves there as on a lattice of 10 (19 and 19, 11
/// and 10), as deep to a twentieth.
pub const FLOUNCE_STEP_MAX_MM: f64 = 20.0;

/// What a garment weighs on the solver, in vertices of a garment without a flounce: `own` vertices and
/// `flounce` more of its flounce, copies on the other side of the body included.
#[allow(clippy::cast_precision_loss)] // some thousands
pub fn load(own: usize, flounce: usize) -> f64 {
    own as f64 + FLOUNCE_VERTEX_COST * flounce as f64
}

/// How much coarser the lattice is made at a time, mm.
const COARSER_MM: f64 = 1.0;

/// How far from the normal of the cloth a flounce in a seam starts, over the other piece, degrees.
pub const FLOUNCE_LEAN_DEG: f64 = 30.0;

/// How a flounce starts on a neckline or an armhole: laid down over the garment, back from the border,
/// so many degrees from the normal of the cloth; and the second try, further out of it. A flounce that
/// stands there has the neck or the arm in its way: it is caught between the arm and the side, and
/// never rests.
pub const FLOUNCE_LAID_DEG: [f64; 2] = [60.0, 30.0];

/// A border is a hem if the cloth goes on down from it by this much of its way on average (within 45
/// degrees), and a waist if up by [`WAIST_UP`]; a neckline or an armhole between the two. Of the
/// reference garments: hems and wide sleeves −1.00 to −0.76, a long sleeve that follows the arm −0.58,
/// armholes −0.08 to 0.05, necklines 0.65 to 0.82, waists 0.97 to 1.00.
const HEM_DOWN: f64 = 0.7;

/// See [`HEM_DOWN`].
const WAIST_UP: f64 = 0.9;

/// How many poses a flounce is tried in.
const POSES: usize = 2;

/// What [`mou_sim::pack::RestVertex::piece`] says of the rings, one after the other from this: past
/// the ids of any piece of a document, and small enough for the shader to tell apart as an `f32`.
pub const FLOUNCE_PIECE: u32 = 1 << 20;

/// A piece of the garment as posed, for the line of the flounce.
#[derive(Clone, Copy)]
pub struct HostPiece<'a> {
    pub mesh: &'a SimMesh,
    pub posed: &'a Placed,
    /// The mirrored copy, if it is cut twice.
    pub copy: Option<&'a Placed>,
}

/// The flounce of the garment being built. Reused from one build to the next.
#[derive(Debug, Default)]
pub struct WornFlounce {
    /// The rings, joined where the garment has a vertex; empty without a flounce.
    rings: FlouncePiece,
    /// The step of their lattice, mm.
    step_mm: f64,
    /// The vertices of the garment without the flounce.
    own_vertices: usize,
    /// In a seam, not on a border.
    in_seam: bool,
    /// Which of the poses it can have it is given: the first, or one after it.
    attempt: usize,
    /// Every ring is there twice, once on each side of the body.
    pair: bool,
    /// It hangs from a hem, on the paper ([`WornFlounce::hangs_from`]).
    hem: bool,
    /// What the edges of the rings are sewn to; the rings follow the pieces of the garment.
    attached: Vec<Attach>,
    /// Where in `attached` the rings are sewn to each other: the garment before.
    joined_from: usize,
    /// The segments of the edges of the rings, one ring after the other, and where each starts.
    counts: Vec<u32>,
    first_count: Vec<u32>,
    /// The first point of the line of each ring.
    first_point: Vec<u32>,
    joints: Vec<FlounceOrigin>,
    /// The line as posed, the cloth beside each of its segments and the directions the flounce leaves
    /// it in; and those of the ring being placed.
    line: Vec<DVec3>,
    beside: Vec<Beside>,
    leaves: Vec<DVec3>,
    own_line: Vec<DVec3>,
    own_leaves: Vec<DVec3>,
    work: Vec<DVec3>,
    /// Per vertex of a piece, its place on the edge being read plus 1; 0 on none.
    on_edge: Vec<u32>,
    third: Vec<Option<Beside>>,
    place_ws: FlounceWorkspace,
}

impl WornFlounce {
    /// How many rings are worn.
    pub fn count(&self) -> usize {
        self.rings.parts().len()
    }

    /// The step of the lattice of its rings, mm.
    pub fn step_mm(&self) -> f64 {
        self.step_mm
    }

    /// In a seam of the garment, not on a border.
    pub fn in_seam(&self) -> bool {
        self.in_seam
    }

    pub fn pair(&self) -> bool {
        self.pair
    }

    pub fn attached(&self) -> &[Attach] {
        &self.attached
    }

    /// Their outlines are meshed with [`WornFlounce::counts`].
    pub fn rings(&self) -> &FlouncePiece {
        &self.rings
    }

    /// None is worn. Keeps the buffers.
    pub fn clear(&mut self) {
        self.rings.clear();
        self.attached.clear();
        self.hem = false;
        self.joined_from = 0;
        self.counts.clear();
        self.first_count.clear();
        self.first_point.clear();
    }

    /// Reads the flounce `of` the pattern on a garment of `pieces` pieces and `vertices` vertices,
    /// whose edges have `count(piece, edge)` segments, on a `hem` or not: where the rings are joined, what they are sewn
    /// to, and the first step to try.
    ///
    /// # Errors
    /// [`FlounceLeftOut::NotMeshed`] if an edge of the line has no segments.
    pub fn lay(
        &mut self,
        of: &GarmentFlounce,
        (pieces, vertices): (usize, usize),
        hem: bool,
        step_mm: f64,
        count: impl Fn(u32, u32) -> Option<u32>,
    ) -> Result<(), FlounceLeftOut> {
        self.clear();
        self.attempt = 0;
        self.own_vertices = vertices;
        (self.in_seam, self.pair) = (of.in_seam, of.pair);
        self.hem = hem && !of.in_seam;
        let on = |stretch: u32| {
            let host = of.host.get(stretch as usize)?;
            Some((host, count(host.piece, host.edge).filter(|&n| n > 0)?))
        };
        // The joints of the pattern, each on the nearest vertex of its edge.
        self.joints.clear();
        let mut start = 0.0;
        let mut joints = of.piece.parts().iter().skip(1).peekable();
        for stretch in 0..small(of.host.len()) {
            let (host, n) = on(stretch).ok_or(FlounceLeftOut::NotMeshed)?;
            while let Some(part) = joints.next_if(|p| p.from_mm < start + host.sewn_mm) {
                let share = (part.from_mm - start) / host.sewn_mm;
                self.joints.push(FlounceOrigin {
                    stretch,
                    along_mm: host.sewn_mm * f64::from(nearest(share, n)) / f64::from(n),
                });
            }
            start += host.sewn_mm;
        }
        of.piece.joined_at(&self.joints, &mut self.rings);

        let parts = self.rings.parts();
        let last = parts.len().wrapping_sub(1);
        let (mut stretch_at, mut stretch) = (0.0, 0);
        let mut point = 0;
        for (k, part) in parts.iter().enumerate() {
            let piece = small(pieces + k);
            self.first_count.push(small(self.counts.len()));
            self.first_point.push(point);
            let to_mm = part.from_mm + part.len_mm;
            for (edge, j) in (0..).zip(part.stretches.clone()) {
                let (host, n) = on(j).ok_or(FlounceLeftOut::NotMeshed)?;
                while stretch < j {
                    stretch_at += of.host[stretch as usize].sewn_mm;
                    stretch += 1;
                }
                let vertex = |mm: f64| nearest((mm - stretch_at) / host.sewn_mm, n);
                let (from, to) = (vertex(part.from_mm), vertex(to_mm));
                if to <= from {
                    return Err(FlounceLeftOut::NotMeshed);
                }
                self.counts.push(to - from);
                point += to - from;
                self.attached.push(Attach {
                    piece,
                    edge,
                    to_piece: host.piece,
                    to_edge: host.edge,
                    to_place: host.place,
                    first: if host.reversed { n - from } else { from },
                    reversed: host.reversed,
                });
            }
            // The cuts and the outer edge: [`WornFlounce::divide`].
            self.counts.extend([0; 3]);
        }
        self.joined_from = self.attached.len();
        for k in 0..parts.len() {
            if k < last || self.rings.closed {
                // The cut at the end of the ring goes out, that at the start of the next comes in.
                let next = if k < last { k + 1 } else { 0 };
                let edges = [k, next].map(|k| small(parts[k].stretches.len()));
                self.attached.push(Attach {
                    piece: small(pieces + k),
                    edge: edges[0],
                    to_piece: small(pieces + next),
                    to_edge: edges[1] + 2,
                    to_place: Place::default(),
                    first: 0,
                    reversed: true,
                });
            }
        }
        // As many vertices as the area has squares, or more: the first step that can do.
        let area = self.rings.area_mm2() * if self.pair { 2.0 } else { 1.0 };
        let room = (LOAD_WANTED - load(vertices, 0)) / FLOUNCE_VERTEX_COST;
        self.step_mm = step_mm;
        while area / (self.step_mm * self.step_mm) > room && self.coarser() {}
        self.divide();
        Ok(())
    }

    /// Whether the flounce of edges `(outline, edge)` hangs from a hem: on the paper, where the grain
    /// is upright, the way out of the cloth is down by [`HEM_DOWN`] on average, as [`WornFlounce::pose`]
    /// asks of it on the body.
    pub fn hangs_from<'a>(edges: impl Iterator<Item = (&'a PatternPiece, usize)>) -> bool {
        let (mut down, mut len) = (0.0, 0.0);
        for (piece, edge) in edges {
            let points = &piece.points;
            let next = points.iter().cycle().skip(1);
            let area: f64 = points.iter().zip(next).map(|(a, b)| a.perp_dot(*b)).sum();
            let line = piece.edges.get(edge).map(|e| e.line.clone());
            let line = line.and_then(|l| points.get(l.start as usize..l.end as usize));
            for pair in line.unwrap_or(&[]).windows(2) {
                // Out of an outline of positive area is `(y, -x)` of its edge `(x, y)`, and `y` is
                // down on the paper.
                let along = pair[1] - pair[0];
                down -= along.x * area.signum();
                len += along.length();
            }
        }
        down > HEM_DOWN * len
    }

    /// Makes the step larger; `false` if it is the largest.
    fn coarser(&mut self) -> bool {
        if self.step_mm + 0.5 * COARSER_MM > FLOUNCE_STEP_MAX_MM {
            return false;
        }
        self.step_mm = (self.step_mm + COARSER_MM).min(FLOUNCE_STEP_MAX_MM);
        true
    }

    /// What to do of rings of so many `vertices` on one side of the body: `true` to mesh them again,
    /// coarser.
    ///
    /// # Errors
    /// [`FlounceLeftOut::TooLarge`] if the garment weighs too much at the coarsest step.
    pub fn too_many(&mut self, vertices: usize) -> Result<bool, FlounceLeftOut> {
        let load = load(self.own_vertices, vertices * (1 + usize::from(self.pair)));
        if load <= LOAD_WANTED {
            return Ok(false);
        }
        if self.coarser() {
            self.divide();
            return Ok(true);
        }
        if load <= LOAD_MOST {
            return Ok(false);
        }
        Err(FlounceLeftOut::TooLarge)
    }

    /// The pose crossed something: whether there is another to try, which
    /// [`WornFlounce::stand`] then gives.
    pub fn other_pose(&mut self) -> bool {
        self.attempt += 1;
        self.attempt < POSES
    }

    /// The pose to give it, for a line whose directions out of the cloth go up by `away_y` on average.
    fn pose(&self, away_y: f64) -> FlouncePose {
        let fin = |lean_deg| FlouncePose::Fin { lean_deg };
        let poses = if self.in_seam {
            [fin(FLOUNCE_LEAN_DEG), fin(0.0)]
        } else if away_y > WAIST_UP {
            [fin(FLOUNCE_LEAN_DEG), FlouncePose::Beyond]
        } else if away_y < -HEM_DOWN {
            [FlouncePose::Beyond, fin(FLOUNCE_LEAN_DEG)]
        } else {
            FLOUNCE_LAID_DEG.map(|deg| fin(-deg))
        };
        poses[self.attempt.min(POSES - 1)]
    }

    /// The segments of the cuts and of the outer edges at the step, and where the cut of a ring is
    /// sewn to the next.
    fn divide(&mut self) {
        let across = segments(self.rings.depth_mm, self.step_mm);
        let rings = self.rings.parts().iter().zip(&self.first_count);
        for (k, (part, &first)) in rings.enumerate() {
            let cuts = first as usize + part.stretches.len();
            // An end that tapers is longer than a cut, and sewn to nothing.
            let long = self.rings.far_mm(k);
            let mut counts = long.map(|mm| segments(mm, self.step_mm));
            if self.facing(k) == Some(k) {
                // Meshed by halves: a vertex on the middle.
                counts[1] = counts[1].next_multiple_of(2);
            }
            self.counts[cuts..cuts + 3].copy_from_slice(&counts);
        }
        // Vertex 0 of a cut, at the inner edge, with the last of the other.
        for attach in &mut self.attached[self.joined_from..] {
            attach.first = across;
        }
    }

    /// The ring on the other side of the body from ring `k`, itself for the one in the middle, if the
    /// line is its own mirror image: they are if their outlines are ([`mou_sim::even::faces`]).
    ///
    /// None for rings with a copy on the other side, which is their image already, and for a flounce
    /// that is not on a hem. Over the garment, at a neckline or a waist, it comes to rest or tangles by
    /// little: with even rings three of the borders of the dress and of the pleated skirt changed
    /// from one to the other, and a flounce lost is worse than one that lies unevenly.
    pub fn facing(&self, k: usize) -> Option<usize> {
        let even = self.hem && !self.pair;
        self.count().checked_sub(1 + k).filter(|_| even)
    }

    /// The segments of the edges of ring `k`: what its mesh is made with.
    pub fn counts(&self, k: usize) -> &[u32] {
        let from = self.first_count.get(k).map_or(0, |&at| at as usize);
        let edges = (self.rings.parts().get(k)).map_or(0, |p| p.stretches.len() + 3);
        self.counts.get(from..from + edges).unwrap_or(&[])
    }

    /// What each edge of ring `k` is, for the trim: its hem is rolled, that of its free ends too.
    pub fn trim(&self, k: usize, out: &mut Vec<Sewn>) {
        out.clear();
        let Some(part) = self.rings.parts().get(k) else {
            return;
        };
        out.resize(part.stretches.len(), Sewn::Seam);
        let cut = |joined: bool| {
            if joined || self.rings.closed {
                Sewn::Seam
            } else {
                Sewn::Edge
            }
        };
        out.extend([cut(k + 1 < self.count()), Sewn::Edge, cut(k > 0)]);
    }

    /// The edges of piece `piece` of the garment that are borders without the flounce.
    pub fn borders(&self, piece: usize) -> impl Iterator<Item = u32> + '_ {
        let hosts = &self.attached[..self.joined_from.min(self.attached.len())];
        let on = hosts.iter().filter(move |a| a.to_piece as usize == piece);
        on.filter(|_| !self.in_seam).map(|a| a.to_edge)
    }

    /// Reads the line on the garment as posed, and the way the flounce leaves it. `piece(k)` is piece
    /// `k` of the seam table.
    pub fn stand<'a>(&mut self, piece: impl Fn(usize) -> Option<HostPiece<'a>>) {
        self.line.clear();
        self.beside.clear();
        let mut end = None;
        for k in 0..self.joined_from {
            let attach = self.attached[k];
            let n = self.segments_of(k) as usize;
            let Some(host) = piece(attach.to_piece as usize) else {
                continue;
            };
            let Place { copy, half } = attach.to_place;
            let edge = if half {
                host.mesh.mirrored_edge(attach.to_edge as usize)
            } else {
                host.mesh.edge(attach.to_edge as usize)
            };
            let posed = match host.copy {
                Some(own) if copy => own,
                _ => host.posed,
            };
            let at = |v: u32| {
                let p = posed.positions.get(v as usize).copied();
                Vec3::from_array(p.unwrap_or_default()).as_dvec3()
            };
            // The cloth beside every segment of the edge: one triangle each.
            self.on_edge.clear();
            self.on_edge.resize(host.mesh.rest.len(), 0);
            for (k, &v) in (1..).zip(edge) {
                self.on_edge[v as usize] = k;
            }
            self.third.clear();
            self.third.resize(edge.len(), None);
            for &[a, b, c] in &host.mesh.triangles {
                for [a, b, c] in [[a, b, c], [b, c, a], [c, a, b]] {
                    let [i, j] = [a, b].map(|v| self.on_edge[v as usize]);
                    if i > 0 && j > 0 && i.abs_diff(j) == 1 {
                        let mut beside = Beside::of(at(a), at(b), at(c));
                        if let Some(own) = beside.as_mut().filter(|_| copy) {
                            // The copy is wound the other way.
                            own.normal = -own.normal;
                        }
                        self.third[i.min(j) as usize - 1] = beside;
                    }
                }
            }
            let first = attach.first as usize;
            let vertex = |k: usize| {
                if attach.reversed {
                    first - k
                } else {
                    first + k
                }
            };
            for k in 0..n {
                let (v, next) = (vertex(k), vertex(k + 1));
                let none = Beside {
                    away: DVec3::ZERO,
                    normal: DVec3::ZERO,
                };
                self.line.push(edge.get(v).map_or(DVec3::ZERO, |&v| at(v)));
                let beside = self.third.get(v.min(next)).copied().flatten();
                self.beside.push(beside.unwrap_or(none));
            }
            end = edge.get(vertex(n)).map(|&v| at(v));
        }
        if !self.rings.closed {
            self.line.extend(end);
        }
        let up: f64 = self.beside.iter().map(|b| b.away.y).sum();
        let pose = self.pose(up / f64::from(small(self.beside.len()).max(1)));
        let how = (self.rings.closed, self.rings.depth_mm);
        let (work, leaves) = (&mut self.work, &mut self.leaves);
        leave(pose, &self.line, &self.beside, how, work, leaves);
    }

    /// How many segments attachment `k` to the garment sews.
    fn segments_of(&self, k: usize) -> u32 {
        // In the order of the rings and of their stretches, with three more counts after each ring.
        let attach = &self.attached[k];
        let ring = attach.piece - self.attached[0].piece;
        let first = self.first_count.get(ring as usize).copied().unwrap_or(0);
        let at = (first + attach.edge) as usize;
        self.counts.get(at).copied().unwrap_or(0)
    }

    /// Where ring `k`, of this `mesh`, starts ([`WornFlounce::stand`] before).
    ///
    /// # Errors
    /// As [`place_flounce`].
    pub fn place(
        &mut self,
        k: usize,
        mesh: &SimMesh,
        field: &SdfGrid,
        out: &mut Placed,
    ) -> Result<FlounceStats, PlaceError> {
        let from = self.first_point.get(k).map_or(0, |&at| at as usize);
        let inner = self.counts(k).len().saturating_sub(3);
        let segments: u32 = self.counts(k)[..inner].iter().sum();
        self.own_line.clear();
        self.own_leaves.clear();
        for k in from..=from + segments as usize {
            // The last ring of a closed line ends where the first starts.
            let k = if k == self.line.len() { 0 } else { k };
            self.own_line.extend(self.line.get(k));
            self.own_leaves.extend(self.leaves.get(k));
        }
        let radius_mm = self.rings.radius_mm;
        let centre: DVec2 = self.rings.at(k, 0.0, -radius_mm);
        let input = FlounceInput3 {
            mesh,
            centre,
            radius_mm,
            line: &self.own_line,
            leaves: &self.own_leaves,
        };
        place_flounce(&input, field, &mut self.place_ws, out)
    }
}

/// The vertex of an edge of `n` segments nearest to the share `share` of its length.
fn nearest(share: f64, n: u32) -> u32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // between 0 and `n`
    let k = (share * f64::from(n)).round().clamp(0.0, f64::from(n)) as u32;
    k
}

fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
