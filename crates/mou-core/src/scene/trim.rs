//! How far every vertex of the garment is from the nearest seam and from the nearest finished
//! edge, on the flat piece (M7, "cuciture"): what the renderer draws grooves, folded edges and
//! rows of stitches from.
//!
//! # Channels
//!
//! A distance to one line is a linear function of the place, so the value the GPU interpolates
//! in a triangle is exact, whatever the triangle, as long as its three vertices speak of the
//! same line. A single "distance from the border" is not that: in the corner of a piece all
//! three vertices are on the border and the whole triangle would be at zero. So every vertex
//! has four distances ([`SEAM_A`], [`SEAM_B`], [`HEM`], [`EDGE`]):
//!
//! - **seams** (sides of the seam table, darts, a centre sewn, a centre open, which the
//!   simulation closes, the edge a waistband is sewn to), in two channels: two stretches that
//!   meet at a corner, or are joined by a side of a triangle that does not run along the
//!   border, are put in different ones wherever two are enough;
//! - **hems**: the free stretches with the cloth above them;
//! - **edges**: every other free stretch (neckline, armhole, waist). Where two of them would
//!   share a triangle (the two sides of a thin strap) one goes in the channel of the hems.
//!
//! A slit (M8) is a part of a seam that is not sewn on the garment worn: its segments are an
//! edge, whatever the rest of the stretch is ([`OpenStretch`]).
//!
//! An edge on the fold is none of these: nothing is sewn there, and nothing is drawn; nor is a
//! buttoned centre, over which the cloth goes on ([`super::worn_buttons`]).
//!
//! What is stored is the *closeness*, [`REACH_MM`] less the distance: zeros say "nothing near".
//! Beside each, how far along the outline the nearest point is, for the stitches: at least 1
//! mm, and negative along a dart and along a waistband, which have no row of stitches beside
//! them on any fabric, and along an edge that is in the channel of the hems and is not one.
//!
//! # Closing the seams
//!
//! The solver leaves the two sides of a seam a fraction of a millimetre apart, and what is
//! under the garment would show in the gap as a dotted line of single pixels. [`SeamClosing`]
//! lists the triangles between the two sides, drawn with the garment: they are of the renderer
//! alone, the simulation never sees them.
//!
//! # Cost
//!
//! Every vertex against the stretches of its piece, by runs of [`RUN`] segments with their
//! box: most are discarded by the box. Nothing is allocated once the buffers have grown.

use glam::DVec2;
use mou_pattern::outline::CentreKind;
use mou_sim::cpu::Link;
use mou_sim::mesh::{NO_EDGE, SimMesh};

/// Distances are told up to here, mm: the deepest row of stitches and a triangle beyond it.
pub const REACH_MM: f32 = 64.0;

/// The channels of [`TrimVertex`].
pub const SEAM_A: usize = 0;
pub const SEAM_B: usize = 1;
pub const HEM: usize = 2;
pub const EDGE: usize = 3;

/// Of one vertex: per channel [`REACH_MM`] less the distance (0: nothing within reach), then
/// per channel how far along the outline the nearest point is, mm, negated as the [module docs](self) say. The bytes of
/// `mou_render::ClothTrim`.
pub type TrimVertex = [[f32; 4]; 2];

/// A free stretch is a hem if the cloth is above it: the mean cosine between its outward side
/// and the way down of the table is at least this.
const HEM_COSINE: f64 = 0.7;

/// Two stretches that meet at less than this angle (its cosine) are one line.
const SMOOTH_COSINE: f64 = 0.85;

/// Segments that share a box.
const RUN: usize = 8;

/// How many times as stiff to bend as its cloth alone a garment is where it is more than one
/// layer (M8, "rigidezza", D175), and how wide each of those strips is, mm. The solver
/// multiplies the bending stiffness of the fabric by these
/// (`mou_sim::pack::pack_stiffened`), so they are ratios, the same for every fabric: nothing
/// packed depends on the fabric (D72).
///
/// The count is of layers. Layers free to slide on each other bend as so many sheets, `n`
/// times one; glued they would be one sheet `n` times as thick, `n³`. A garment is nearer
/// the first: its layers are held along one line of stitches or one fold. None of these is
/// measured; the widths are those of the fitting toile, not the margins of the document.
///
/// - **Seam**: the two allowances pressed open, each lying on its own side and held by the
///   seam alone: two layers on either side of the line, over the width of an allowance.
pub const SEAM_TIMES: f32 = 2.0;
pub const SEAM_MM: f32 = 10.0;
/// - **Hem**: turned twice, three layers over its depth.
pub const HEM_TIMES: f32 = 3.0;
pub const HEM_MM: f32 = 20.0;
/// - **Other finished edges** (neckline, armhole): a facing or a binding, two layers.
pub const EDGE_TIMES: f32 = 2.0;
pub const EDGE_MM: f32 = 10.0;
/// - **Zip**: the two tapes with the chain between them, 25 mm in all, on the allowances.
///   A zip is chosen for its cloth (a light invisible one for silk, brass teeth for denim),
///   which a ratio says better than one stiffness for all would: thirty times the cloth is
///   2.4 gf·cm²/cm on calico (KES `B`: a light coil zip closed, tape and chain, is a few),
///   0.5 on silk, 24 on denim. Measured on the dress and the wheel skirt in three fabrics:
///   at 30 the cloth no longer folds along the zip (a mean of 2–8° across it, 25–100°
///   before), and 170 changes nothing more.
pub const ZIP_TIMES: f32 = 30.0;
pub const ZIP_MM: f32 = 12.5;

/// How many times as stiff to bend as its cloth alone the garment is at a vertex: the
/// strips of [`SEAM_TIMES`], [`HEM_TIMES`], [`EDGE_TIMES`] and [`ZIP_TIMES`], each for the
/// share of the vertex that is in it, the stiffest of them. `zip` is the closeness of the
/// line of a zip (`ZIP_REACH_MM` less the distance) where the vertex is beside its length,
/// 0 elsewhere; `step_mm` the side of the lattice.
///
/// The share: a vertex stands for the cloth half a step to either side of it, so one at
/// `d` from a line has `[d − step/2, d + step/2]` (what of it is on the piece), and the
/// strip is `[0, width]`. Strips side by side bend along the line as the sum of their
/// stiffnesses, hence the mean by width.
#[must_use]
pub fn stiffness(trim: &TrimVertex, zip: f32, step_mm: f32) -> f32 {
    let share = |closeness, reach, width| strip(closeness, reach, width, step_mm);
    let [near, along] = trim;
    // An edge that is in the channel of the hems and is not one says so in its place.
    let (hem, edge) = if along[HEM] < 0.0 {
        (0.0, near[EDGE].max(near[HEM]))
    } else {
        (near[HEM], near[EDGE])
    };
    let more = [
        (SEAM_TIMES - 1.0) * share(near[SEAM_A].max(near[SEAM_B]), REACH_MM, SEAM_MM),
        (HEM_TIMES - 1.0) * share(hem, REACH_MM, HEM_MM),
        (EDGE_TIMES - 1.0) * share(edge, REACH_MM, EDGE_MM),
        (ZIP_TIMES - 1.0) * share(zip, super::worn_zip::ZIP_REACH_MM, ZIP_MM),
    ];
    1.0 + more.into_iter().fold(0.0, f32::max)
}

/// Makes `out`, one per vertex of `mesh`, at least `times` in the strip `width` mm wide beside `line`,
/// vertices of its border: on the traced half, and the same on its image.
pub(super) fn stiffen_beside(
    mesh: &SimMesh,
    line: &[u32],
    (times, width): (f32, f32),
    step_mm: f32,
    out: &mut [f32],
) {
    let half = (mesh.mirrored_from as usize).min(mesh.rest.len());
    let reach = f64::from(width + step_mm);
    for w in line.windows(2) {
        let (a, b) = (mesh.rest[w[0] as usize], mesh.rest[w[1] as usize]);
        let ab = b - a;
        for (p, own) in mesh.rest[..half].iter().zip(out.iter_mut()) {
            let t = ((*p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
            let d = p.distance(a + ab * t);
            if d < reach {
                #[expect(clippy::cast_possible_truncation, reason = "a distance on the piece")]
                let near = REACH_MM - d as f32;
                *own = own.max(1.0 + (times - 1.0) * strip(near, REACH_MM, width, step_mm));
            }
        }
    }
    for (v, &image) in mesh.mirror.iter().enumerate().take(half) {
        out[image as usize] = out[v];
    }
}

/// The share of a vertex, `reach` less `closeness` from a line, that is in the strip `width`
/// wide beside it: see [`stiffness`].
pub(super) fn strip(closeness: f32, reach: f32, width: f32, step_mm: f32) -> f32 {
    if closeness <= 0.0 {
        return 0.0;
    }
    let d = reach - closeness;
    let (low, high) = ((d - 0.5 * step_mm).max(0.0), d + 0.5 * step_mm);
    ((width.min(high) - low) / (high - low)).clamp(0.0, 1.0)
}

/// A part of a stretch of the outline that is a slit: of [`SimMesh::edge`] of `edge`, the
/// vertices from `first` to `last`, both on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenStretch {
    pub edge: u32,
    pub first: usize,
    pub last: usize,
}

/// What a stretch of the outline is to the seam table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sewn {
    /// In no seam.
    #[default]
    No,
    /// A leg of a dart.
    Dart,
    /// A side of any other seam.
    Seam,
    /// In no seam, but a waistband (M8-T17), a collar or a cuff (M10) is sewn to it: no longer a
    /// finished edge.
    Band,
    /// A buttoned centre (M8): held closed, but the cloth above goes on over it to its lap.
    Lap,
    /// In no seam and a finished edge, never a hem, whichever way it faces on the table: the outer
    /// edge of a flounce (M8), which goes round, and its free ends.
    Edge,
}

/// The channel of a stretch on the fold: none.
const NO_CHANNEL: usize = usize::MAX;

/// Consecutive segments of one stretch.
#[derive(Clone, Copy, Debug)]
struct Run {
    min: DVec2,
    max: DVec2,
    channel: usize,
    negated: bool,
    first: usize,
    end: usize,
}

/// Buffers of [`TrimWork::write`], kept from one piece to the next.
#[derive(Debug, Default)]
pub struct TrimWork {
    /// Per stretch, its channel.
    channel: Vec<usize>,
    /// Per stretch, whether its `along` is negative: a dart, an edge in the channel of the hems.
    negated: Vec<bool>,
    /// Per vertex of the border, the stretches it is on.
    on: Vec<[u32; 2]>,
    /// Stretches that want different channels.
    apart: Vec<[u32; 2]>,
    /// Stretches of one line, that want the same.
    joined: Vec<[u32; 2]>,
    /// Per stretch, whether its channel is decided; and those whose neighbours are not.
    parted: Vec<bool>,
    todo: Vec<u32>,
    /// Segments: start, end, and the place of the start along the outline.
    segments: Vec<(DVec2, DVec2, f64)>,
    runs: Vec<Run>,
}

impl TrimWork {
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes into `out` one element per vertex of `mesh`. `centre` as for the mesh (may be
    /// empty); `sewn` what the seam table says of each stretch.
    pub fn write(
        &mut self,
        mesh: &SimMesh,
        centre: &[Option<CentreKind>],
        sewn: &[Sewn],
        out: &mut Vec<TrimVertex>,
    ) {
        self.write_open(mesh, centre, sewn, &[], out);
    }

    /// [`TrimWork::write`] with the parts `open` of the sewn stretches left open as slits.
    pub fn write_open(
        &mut self,
        mesh: &SimMesh,
        centre: &[Option<CentreKind>],
        sewn: &[Sewn],
        open: &[OpenStretch],
        out: &mut Vec<TrimVertex>,
    ) {
        out.clear();
        self.classify(mesh, centre, sewn);
        self.part(mesh, sewn);
        self.lay_segments(mesh, open);
        let half = (mesh.mirrored_from as usize).min(mesh.rest.len());
        out.extend(mesh.rest[..half].iter().map(|&p| self.nearest(p)));
        // The nearest border of a point of the traced half is on that half: what the other
        // half has is nearer to the image of the point.
        out.resize(mesh.rest.len(), TrimVertex::default());
        for (v, &image) in mesh.mirror.iter().enumerate().take(half) {
            out[image as usize] = out[v];
        }
    }

    fn classify(&mut self, mesh: &SimMesh, centre: &[Option<CentreKind>], sewn: &[Sewn]) {
        self.channel.clear();
        self.negated.clear();
        for e in 0..mesh.edges as usize {
            let channel = match centre.get(e).copied().flatten() {
                Some(CentreKind::Fold) => NO_CHANNEL,
                Some(CentreKind::Open) if sewn.get(e) == Some(&Sewn::Lap) => NO_CHANNEL,
                Some(CentreKind::Seam | CentreKind::Open) => SEAM_A,
                None => match sewn.get(e).copied().unwrap_or_default() {
                    Sewn::Seam | Sewn::Dart | Sewn::Band => SEAM_A,
                    Sewn::No if is_hem(mesh, e) => HEM,
                    Sewn::No | Sewn::Edge => EDGE,
                    Sewn::Lap => NO_CHANNEL,
                },
            };
            self.channel.push(channel);
            self.negated
                .push(matches!(sewn.get(e), Some(Sewn::Dart | Sewn::Band)));
        }
    }

    /// Two lines of a family (the seams, the free edges) that meet at a corner, or are joined
    /// across a triangle, go in different channels; so do a dart and the seam it starts from, and
    /// a hem and another edge, whose `along` have different signs in one channel.
    fn part(&mut self, mesh: &SimMesh, sewn: &[Sewn]) {
        let border = mesh
            .vertex_edge
            .iter()
            .take_while(|&&e| e != NO_EDGE)
            .count();
        self.on.clear();
        self.on.resize(border, [NO_EDGE; 2]);
        for (e, &channel) in (0..).zip(&self.channel) {
            if channel == NO_CHANNEL {
                continue;
            }
            for &v in mesh.edge(e as usize) {
                if let Some(on) = self.on.get_mut(v as usize) {
                    let slot = usize::from(on[0] != NO_EDGE);
                    on[slot] = e;
                }
            }
        }
        self.apart.clear();
        self.joined.clear();
        for t in mesh.triangles.iter().take(mesh.first_half as usize) {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let (Some(a), Some(b)) = (self.on.get(a as usize), self.on.get(b as usize)) else {
                    continue;
                };
                for seams in [true, false] {
                    let of = |on: &[u32; 2]| {
                        on.map(|e| {
                            let kept = e != NO_EDGE && is_seam(self.channel[e as usize]) == seams;
                            kept.then_some(e)
                        })
                    };
                    let (a, b) = (of(a), of(b));
                    if a.iter().flatten().any(|e| b.contains(&Some(*e))) {
                        continue;
                    }
                    for x in a.into_iter().flatten() {
                        for y in b.into_iter().flatten() {
                            self.apart.push([x.min(y), x.max(y)]);
                        }
                    }
                }
            }
        }
        let n = small(self.channel.len());
        for e in 0..n {
            let next = (e + 1) % n;
            let dart = |e: u32| sewn.get(e as usize) == Some(&Sewn::Dart);
            let [mine, other] = [e, next].map(|e| self.channel[e as usize]);
            if mine == NO_CHANNEL || other == NO_CHANNEL || is_seam(mine) != is_seam(other) {
                continue;
            }
            // The two legs of a dart are one line to the eye.
            let legs = dart(e) && dart(next);
            let band = |e: u32| sewn.get(e as usize) == Some(&Sewn::Band);
            let alike = dart(e) == dart(next) && band(e) == band(next) && mine == other;
            if legs || (alike && goes_on(mesh, e as usize, next as usize)) {
                self.joined.push([e, next]);
            } else {
                self.apart.push([e.min(next), e.max(next)]);
            }
        }
        self.apart.sort_unstable();
        self.apart.dedup();
        self.colour();
    }

    /// Two colours, each group of stretches from its first: what a stretch goes on in gets its
    /// channel, its neighbours the other of the family. The hems keep theirs. In a ring of an
    /// odd number two neighbours share one.
    fn colour(&mut self) {
        let n = small(self.channel.len());
        self.parted.clear();
        self.parted.extend(self.channel.iter().map(|&c| c == HEM));
        self.todo.clear();
        self.todo
            .extend((0..n).filter(|&e| self.channel[e as usize] == HEM));
        for first in 0..=n {
            while let Some(e) = self.todo.pop() {
                let mine = self.channel[e as usize];
                let other = if is_seam(mine) {
                    SEAM_A + SEAM_B - mine
                } else {
                    HEM + EDGE - mine
                };
                let same = self.joined.iter().map(|&pair| (pair, mine));
                for ([x, y], channel) in same.chain(self.apart.iter().map(|&pair| (pair, other))) {
                    let next = if x == e {
                        y
                    } else if y == e {
                        x
                    } else {
                        continue;
                    };
                    if !self.parted[next as usize] {
                        self.parted[next as usize] = true;
                        self.channel[next as usize] = channel;
                        self.negated[next as usize] |= channel == HEM;
                        self.todo.push(next);
                    }
                }
            }
            if first < n
                && self.channel[first as usize] != NO_CHANNEL
                && !self.parted[first as usize]
            {
                self.parted[first as usize] = true;
                self.todo.push(first);
            }
        }
    }

    fn lay_segments(&mut self, mesh: &SimMesh, open: &[OpenStretch]) {
        self.segments.clear();
        self.runs.clear();
        let n = self.channel.len();
        // The length along the outline starts over between two stretches of different
        // channels, where nothing is interpolated across.
        let start = (0..n)
            .find(|&e| self.channel[e] != self.channel[(e + n - 1) % n])
            .unwrap_or(0);
        let mut along = 1.0;
        for e in (start..n).chain(0..start) {
            let whole = self.channel[e];
            let slit = |k: usize| {
                let here = |o: &OpenStretch| o.edge as usize == e && (o.first..o.last).contains(&k);
                open.iter().any(here)
            };
            let mut from = self.segments.len();
            let mut was = slit(0);
            for (k, w) in mesh.edge(e).windows(2).enumerate() {
                let is = slit(k);
                if is != was {
                    self.lay_runs(e, from, was);
                    (from, was) = (self.segments.len(), is);
                }
                let (a, b) = (mesh.rest[w[0] as usize], mesh.rest[w[1] as usize]);
                if whole != NO_CHANNEL {
                    self.segments.push((a, b, along));
                }
                along += a.distance(b);
            }
            self.lay_runs(e, from, was);
        }
    }

    /// The runs of the segments from `from` on, all of stretch `e` and all of a `slit` or not.
    fn lay_runs(&mut self, e: usize, from: usize, slit: bool) {
        let (channel, negated) = if slit {
            (EDGE, false)
        } else {
            (self.channel[e], self.negated[e])
        };
        for first in (from..self.segments.len()).step_by(RUN) {
            let end = (first + RUN).min(self.segments.len());
            let (mut min, mut max) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
            for &(a, b, _) in &self.segments[first..end] {
                min = min.min(a).min(b);
                max = max.max(a).max(b);
            }
            self.runs.push(Run {
                min,
                max,
                channel,
                negated,
                first,
                end,
            });
        }
    }

    fn nearest(&self, p: DVec2) -> TrimVertex {
        let reach = f64::from(REACH_MM);
        let mut best = [reach * reach; 4];
        let mut along = [0.0; 4];
        for run in &self.runs {
            let best = &mut best[run.channel];
            if p.distance_squared(p.clamp(run.min, run.max)) >= *best {
                continue;
            }
            for &(a, b, at) in &self.segments[run.first..run.end] {
                let ab = b - a;
                let len2 = ab.length_squared();
                let t = if len2 > 0.0 {
                    ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let d2 = p.distance_squared(a + ab * t);
                if d2 < *best {
                    *best = d2;
                    let at = at + t * len2.sqrt();
                    along[run.channel] = if run.negated { -at } else { at };
                }
            }
        }
        #[allow(clippy::cast_possible_truncation)] // f64 → f32 is the point
        [
            best.map(|d2| (reach - d2.sqrt()) as f32),
            along.map(|s| s as f32),
        ]
    }
}

/// The triangles that close the seams of a garment: see the [module docs](self).
#[derive(Debug, Default)]
pub struct SeamClosing {
    /// Three vertices of the garment per triangle.
    pub indices: Vec<u32>,
    /// The segments of the sewn border, as the border runs seen from the face side.
    segments: Vec<[u32; 2]>,
    /// The same, the lower vertex first, sorted.
    known: Vec<[u32; 2]>,
    /// Every pair of the sewing both ways, sorted.
    pairs: Vec<[u32; 2]>,
}

impl SeamClosing {
    pub fn new() -> Self {
        Self::default()
    }

    /// Nothing sewn yet.
    pub fn start(&mut self) {
        self.indices.clear();
        self.segments.clear();
    }

    /// The sewn stretches of a piece whose vertices start at `first`, and at `copy` those of
    /// its mirrored copy if it has one.
    pub fn piece(
        &mut self,
        mesh: &SimMesh,
        centre: &[Option<CentreKind>],
        sewn: &[Sewn],
        first: u32,
        copy: Option<u32>,
    ) {
        for e in 0..mesh.edges as usize {
            let closed = match centre.get(e).copied().flatten() {
                Some(CentreKind::Fold) => false,
                Some(CentreKind::Seam | CentreKind::Open) => true,
                None => matches!(sewn.get(e), Some(Sewn::Seam | Sewn::Dart)),
            };
            if !closed {
                continue;
            }
            // The other half, and the copy, run backwards; the other half of the copy does not.
            for (edge, turned) in [(mesh.edge(e), false), (mesh.mirrored_edge(e), true)] {
                for (base, turned) in [(Some(first), turned), (copy, !turned)] {
                    let Some(base) = base else { continue };
                    self.segments.extend(edge.windows(2).map(|w| {
                        let [a, b] = [base + w[0], base + w[1]];
                        if turned { [b, a] } else { [a, b] }
                    }));
                }
            }
        }
    }

    /// The triangles between every two segments whose ends the `links` sew together.
    pub fn close(&mut self, links: &[Link]) {
        self.known.clear();
        self.known
            .extend(self.segments.iter().map(|&[a, b]| [a.min(b), a.max(b)]));
        self.known.sort_unstable();
        self.pairs.clear();
        self.pairs
            .extend(links.iter().flat_map(|l| [[l.a, l.b], [l.b, l.a]]));
        self.pairs.sort_unstable();
        // Where several seams meet, the hole between their corners.
        for pair in self.pairs.windows(2) {
            if pair[0][0] == pair[1][0] && pair[0][1] != pair[1][1] {
                self.indices.extend([pair[0][0], pair[0][1], pair[1][1]]);
            }
        }
        for &[a, b] in &self.segments {
            // An end of a dart is one vertex of both legs: sewn to itself.
            for a2 in sewn_to(&self.pairs, a).chain([a]) {
                for b2 in sewn_to(&self.pairs, b).chain([b]) {
                    let other = [a2.min(b2), a2.max(b2)];
                    // Each seam from one of its sides.
                    if [a.min(b), a.max(b)] >= other || self.known.binary_search(&other).is_err() {
                        continue;
                    }
                    if a2 != a {
                        self.indices.extend([b, a, a2]);
                    }
                    if b2 != b {
                        self.indices.extend([b, a2, b2]);
                    }
                }
            }
        }
    }
}

/// The vertices `v` is sewn to, in the sorted `pairs`.
fn sewn_to(pairs: &[[u32; 2]], v: u32) -> impl Iterator<Item = u32> + '_ {
    let from = pairs.partition_point(|p| p[0] < v);
    pairs[from..]
        .iter()
        .take_while(move |p| p[0] == v)
        .map(|p| p[1])
}

/// Whether stretch `b` goes on from the end of stretch `a` without a corner.
fn goes_on(mesh: &SimMesh, a: usize, b: usize) -> bool {
    let ([.., before, end], [start, after, ..]) = (mesh.edge(a), mesh.edge(b)) else {
        return false;
    };
    let at = |v: &u32| mesh.rest[*v as usize];
    let (into, out) = (at(end) - at(before), at(after) - at(start));
    end == start && into.dot(out) >= SMOOTH_COSINE * into.length() * out.length()
}

fn is_seam(channel: usize) -> bool {
    channel == SEAM_A || channel == SEAM_B
}

/// A count of stretches: never near 2^32.
fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Whether the cloth is above stretch `edge` of the outline, which runs counter-clockwise as
/// seen on the table (y down): the outward side of a segment `(x, y)` is `(−y, x)`.
pub(super) fn is_hem(mesh: &SimMesh, edge: usize) -> bool {
    let (mut down, mut len) = (0.0, 0.0);
    for w in mesh.edge(edge).windows(2) {
        let d = mesh.rest[w[1] as usize] - mesh.rest[w[0] as usize];
        down += d.x;
        len += d.length();
    }
    down >= HEM_COSINE * len
}
