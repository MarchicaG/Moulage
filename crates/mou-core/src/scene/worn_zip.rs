//! Where the zips are on the garment as worn (M8-T12, D161): the closures the user chose
//! ([`ClosureSet`]) or, without any, the opening found by itself (D116). For the renderer
//! alone: the solver keeps the seam closed as it always did and never sees any of this.
//!
//! # What the renderer gets
//!
//! - [`ZipVertex`], one per vertex of the garment: how close the line of the nearest zip is and
//!   how far along it. The cloth shader draws the teeth, the two folded edges and the rows of
//!   stitches from these, on the triangles of the garment: nothing floats over the cloth and
//!   nothing can sink into it. As in [`super::trim`], the distance from *one* line is linear in
//!   a triangle, so the value the GPU interpolates is right.
//! - [`ZipPart`], the few solid things: a slider with its pull, a stop. Each says between which
//!   vertices of the two sides it is, and the renderer reads their positions on the GPU.
//!
//! # Which seams
//!
//! Closures that go on into each other ([`super::SeamClosure::group`]) are one zip: one
//! length, one slider. On a centre both halves of the garment have a side; with
//! [`ClosurePlace::Left`] only the traced half, the left of the wearer, has the two of them.
//!
//! The garment is worn with the zip closed, so the slider is at the end that is open on the free
//! border, whichever way the zip goes; with both ends open, or neither, at the higher one.
//!
//! A zip under a fly is covered: it is not drawn ([`super::worn_buttons`] draws the topstitching),
//! but the cloth is as stiff there as beside any other.
//!
//! # Cost
//!
//! Only pieces with a side of a zip are walked, and most vertices are discarded by the box of
//! the side. Nothing is allocated once the buffers have grown.

use glam::DVec2;
use mou_pattern::seams::SeamTable;
use mou_sim::mesh::SimMesh;

use super::closures::ClosureSet;
use crate::update::ClosurePlace;

/// Distances from a zip are told up to here, mm: its row of stitches, and a triangle beyond.
pub const ZIP_REACH_MM: f32 = 40.0;
/// Added to the distance from an end that is open: nothing is drawn as an end there. A garment
/// is never this long.
pub const ZIP_OPEN_MM: f32 = 16_384.0;
/// How far from its end the slider is, mm; and the place its pull hangs to.
const SLIDER_AT_MM: f64 = 6.0;
const PULL_AT_MM: f64 = 26.0;
/// How far from the other end the stop is, mm.
const STOP_AT_MM: f64 = 2.0;
/// A zip shorter than this has no stop beside its slider, mm.
const SHORT_MM: f64 = 15.0;
/// Shorter openings are nothing to draw, mm.
const LEAST_MM: f64 = 1.0;

/// Of one vertex: [`ZIP_REACH_MM`] less the distance from the line of the zip on the flat piece
/// (0: none within reach); how far along it from the end of the slider, and how far from there
/// to the other end, both mm, below 0 where it is sewn and [`ZIP_OPEN_MM`] more where that
/// end is open; the side of the zip, 1 or -1. The bytes of `mou_render::ClothZipVertex`.
pub type ZipVertex = [f32; 4];

/// What a [`ZipPart`] is.
pub const SLIDER: u32 = 0;
pub const STOP: u32 = 1;

/// A solid part of a zip: the fields of `mou_render::ZipPart`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ZipPart {
    /// Where it is: between vertices 0 and 1 of the garment on one side, 2 and 3 on the other,
    /// both pairs from the slider's end of the zip to the other.
    pub at: [u32; 4],
    /// The same for the place it points to, towards the other end.
    pub to: [u32; 4],
    /// How far between the two vertices of each side: of `at`, then of `to`.
    pub share: [f32; 4],
    /// [`SLIDER`] or [`STOP`].
    pub kind: u32,
}

/// The zips of a garment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WornZips {
    /// One per vertex of the garment, or empty: no zip.
    pub vertices: Vec<ZipVertex>,
    pub parts: Vec<ZipPart>,
}

/// A piece of the garment as [`ZipWork::write`] reads it, in the order of the seam table.
#[derive(Clone, Copy)]
pub struct ZipPiece<'a> {
    pub mesh: &'a SimMesh,
    /// Its first vertex in the garment, and that of its mirrored copy.
    pub first: u32,
    pub copy: Option<u32>,
    /// Its vertices where the garment is posed.
    pub posed: &'a [[f32; 3]],
}

/// An edge of a piece along a zip.
#[derive(Clone, Copy, Debug)]
struct Side {
    /// Index into [`ZipWork::links`].
    link: usize,
    piece: usize,
    edge: usize,
    /// Where its first and its last vertex are on the zip, mm.
    z: [f64; 2],
    /// 1 on one side of the zip, -1 on the other.
    sign: f32,
    /// Its image in the other half is the other side.
    both: bool,
}

/// A run of a zip: one closure of its group, or the whole opening found by itself.
#[derive(Clone, Copy, Debug)]
struct Link {
    group: u32,
    /// The places of its two ends as posed, and whether each is open.
    ends: [[f32; 3]; 2],
    open: [bool; 2],
    len: f64,
    placed: bool,
    /// Where it starts on the zip, and whether the zip runs against it.
    from: f64,
    turned: bool,
    /// Length of the zip, and which of its ends are open.
    total: f64,
    zip_open: [bool; 2],
}

/// Buffers of [`ZipWork::write`], kept from one garment to the next.
#[derive(Debug, Default)]
pub struct ZipWork {
    links: Vec<Link>,
    sides: Vec<Side>,
    /// The runs of the zip being laid, in its order, and whether each is turned.
    order: Vec<(usize, bool)>,
    /// Segments of the side being read: start, end, and their places on the zip.
    segments: Vec<(DVec2, DVec2, [f64; 2])>,
}

fn distance2(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum()
}

impl ZipWork {
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes into `out` the zips of the garment of `vertices` vertices made of the pieces
    /// `piece(k)`: those of `closures`, or, if the user chose none, the opening found by itself,
    /// `found`: per run of seams, from the top down, its first seam and how much of it is open.
    /// Those of `closures` that are `covered` are left out.
    pub fn write<'a>(
        &mut self,
        (closures, covered): (&ClosureSet, impl Fn(u32) -> bool),
        found: impl Iterator<Item = (u32, f64)>,
        table: &SeamTable,
        piece: impl Fn(usize) -> Option<ZipPiece<'a>>,
        vertices: usize,
        out: &mut WornZips,
    ) {
        out.vertices.clear();
        out.parts.clear();
        self.links.clear();
        self.sides.clear();
        if closures.chosen() {
            self.read_closures(closures, &covered, &piece);
        } else {
            self.read_found(found, table, &piece);
        }
        if self.links.is_empty() {
            return;
        }
        for group in 0..self.links.len() {
            let group = self.links[group].group;
            if self.links.iter().any(|l| l.group == group && !l.placed) {
                self.lay(group);
            }
        }
        for s in &mut self.sides {
            let link = &self.links[s.link];
            s.z =
                s.z.map(|z| link.from + if link.turned { link.len - z } else { z });
        }
        out.vertices.resize(vertices, ZipVertex::default());
        for i in 0..self.sides.len() {
            self.write_side(i, &piece, &mut out.vertices);
        }
        for i in 0..self.links.len() {
            // Each zip once: from the run it starts with.
            if self.links[i].from == 0.0 {
                self.write_parts(i, &piece, &mut out.parts);
            }
        }
    }

    fn read_closures<'a>(
        &mut self,
        set: &ClosureSet,
        covered: &impl Fn(u32) -> bool,
        piece: &impl Fn(usize) -> Option<ZipPiece<'a>>,
    ) {
        for (i, c) in (0..).zip(&set.closures) {
            if c.problem.is_some() || c.open_mm() < LEAST_MM || covered(i) {
                continue;
            }
            let link = self.links.len();
            let first = self.sides.len();
            for e in set.edges_of(i) {
                // The second side of a seam comes after the first: an even number of them.
                let second = self.sides[first..].iter().any(|s| {
                    s.sign > 0.0
                        && (s.z[0].min(s.z[1]) + c.span[0] - e.chain_mm[0].min(e.chain_mm[1])).abs()
                            < 1e-6
                });
                self.sides.push(Side {
                    link,
                    piece: e.piece as usize,
                    edge: e.edge as usize,
                    z: e.chain_mm.map(|x| x - c.span[0]),
                    sign: if second { -1.0 } else { 1.0 },
                    both: matches!(
                        c.place,
                        ClosurePlace::CentreFront | ClosurePlace::CentreBack
                    ),
                });
            }
            self.push_link(c.group, first, c.open_mm(), c.reaches, piece);
        }
    }

    /// The opening of D116: down a centre, from the top.
    fn read_found<'a>(
        &mut self,
        found: impl Iterator<Item = (u32, f64)>,
        table: &SeamTable,
        piece: &impl Fn(usize) -> Option<ZipPiece<'a>>,
    ) {
        let height = |s: &Side, z: f64| place_on(s, z, piece).map_or(f32::MIN, |p| p[1]);
        let mut at = 0.0;
        // Whether it is open down to the end of the centre.
        let mut through = false;
        for (run, open_mm) in found {
            let Some(run) = table.runs.iter().find(|r| r.seams.start == run) else {
                continue;
            };
            let from = self.sides.len();
            for label in run.seams.clone() {
                let Some(seam) = table.seams.get(label as usize) else {
                    continue;
                };
                let k = usize::from(seam.sides[0].twin);
                let mut side = Side {
                    link: 0,
                    piece: seam.sides[k].piece as usize,
                    edge: seam.sides[k].edge as usize,
                    z: [0.0, seam.len_mm[k]],
                    sign: 1.0,
                    both: true,
                };
                if height(&side, 0.0) < height(&side, seam.len_mm[k]) {
                    side.z.reverse();
                }
                self.sides.push(side);
            }
            self.sides[from..].sort_by(|a, b| height(b, 0.0).total_cmp(&height(a, 0.0)));
            let top = at;
            for s in &mut self.sides[from..] {
                let len = s.z[0].max(s.z[1]);
                s.z = s.z.map(|z| z + at);
                at += len;
            }
            through = at - top <= open_mm + 0.01;
            if !through {
                at = top + open_mm;
                break;
            }
        }
        if at >= LEAST_MM && at.is_finite() {
            self.push_link(0, 0, at, [true, through], piece);
        } else {
            self.sides.clear();
        }
    }

    /// The run of the sides from `first` on, `len` mm long.
    fn push_link<'a>(
        &mut self,
        group: u32,
        first: usize,
        len: f64,
        open: [bool; 2],
        piece: &impl Fn(usize) -> Option<ZipPiece<'a>>,
    ) {
        let ends = [0.0, len].map(|z| {
            nearest_side(&self.sides[first..], z, |_| true)
                .and_then(|s| place_on(s, z, piece))
                .unwrap_or_default()
        });
        self.links.push(Link {
            group,
            ends,
            open,
            len,
            placed: false,
            from: 0.0,
            turned: false,
            total: len,
            zip_open: open,
        });
    }

    /// Puts the runs of `group` one after the other, where their open ends meet, and the
    /// zero of the zip at the end of its slider.
    fn lay(&mut self, group: u32) {
        let Self { links, order, .. } = self;
        order.clear();
        let Some(first) = links.iter().position(|l| l.group == group) else {
            return;
        };
        links[first].placed = true;
        order.push((first, false));
        // Each time the nearest of the runs left, to one end of those laid or to the other.
        loop {
            let end = |links: &[Link], (i, turned): (usize, bool), last: bool| {
                let k = usize::from(turned != last);
                (links[i].ends[k], links[i].open[k])
            };
            let head = end(links, order[0], false);
            let tail = end(links, order[order.len() - 1], true);
            let mut best: Option<(f32, usize, bool, bool)> = None;
            for (i, l) in links.iter().enumerate() {
                if l.group != group || l.placed {
                    continue;
                }
                for k in [0, 1] {
                    for (at_tail, (place, open)) in [(true, tail), (false, head)] {
                        // Ends that are not open meet nothing: only if there is no other.
                        let far = if open && l.open[k] { 0.0 } else { 1e9 };
                        let d = distance2(place, l.ends[k]) + far;
                        if best.is_none_or(|b| d < b.0) {
                            // At the tail it starts with the end that meets, at the head it
                            // ends with it.
                            best = Some((d, i, (k == 1) == at_tail, at_tail));
                        }
                    }
                }
            }
            let Some((_, i, turned, at_tail)) = best else {
                break;
            };
            links[i].placed = true;
            if at_tail {
                order.push((i, turned));
            } else {
                order.insert(0, (i, turned));
            }
        }
        let at = |(i, turned): (usize, bool), last: bool| {
            let k = usize::from(turned != last);
            (links[i].ends[k][1], links[i].open[k])
        };
        let (start, end) = (at(order[0], false), at(order[order.len() - 1], true));
        let slider_last = if start.1 == end.1 {
            end.0 > start.0
        } else {
            end.1
        };
        if slider_last {
            order.reverse();
            for o in order.iter_mut() {
                o.1 = !o.1;
            }
        }
        let open = if slider_last {
            [end.1, start.1]
        } else {
            [start.1, end.1]
        };
        let total = order.iter().map(|&(i, _)| links[i].len).sum();
        let mut from = 0.0;
        for &(i, turned) in order.iter() {
            let l = &mut links[i];
            (l.from, l.turned, l.total, l.zip_open) = (from, turned, total, open);
            from += l.len;
        }
    }

    /// The vertices near side `i`.
    #[allow(clippy::cast_possible_truncation)] // f64 to f32 is the point
    fn write_side<'a>(
        &mut self,
        i: usize,
        piece: &impl Fn(usize) -> Option<ZipPiece<'a>>,
        out: &mut [ZipVertex],
    ) {
        let s = self.sides[i];
        let Some(of) = piece(s.piece) else { return };
        let (mesh, link) = (of.mesh, self.links[s.link]);
        let edge = mesh.edge(s.edge);
        let reach = f64::from(ZIP_REACH_MM);
        self.segments.clear();
        let (mut min, mut max) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        #[allow(clippy::cast_precision_loss)] // vertices of an edge
        let steps = edge.len().saturating_sub(1).max(1) as f64;
        let mut from = s.z[0];
        for (k, w) in (1..).zip(edge.windows(2)) {
            let [a, b] = [w[0], w[1]].map(|v| mesh.rest[v as usize]);
            let to = s.z[0] + (s.z[1] - s.z[0]) * f64::from(k) / steps;
            self.segments.push((a, b, [from, to]));
            from = to;
            min = min.min(a).min(b);
            max = max.max(a).max(b);
        }
        (min, max) = (min - reach, max + reach);
        let last = self.segments.len().saturating_sub(1);
        let half = (mesh.mirrored_from as usize).min(mesh.rest.len());
        let far = |z: f64, open: bool| z as f32 + if open { ZIP_OPEN_MM } else { 0.0 };
        for (v, &p) in mesh.rest[..half].iter().enumerate() {
            if p.cmplt(min).any() || p.cmpgt(max).any() {
                continue;
            }
            let mut best = (reach * reach, 0.0);
            for (k, &(a, b, z)) in self.segments.iter().enumerate() {
                let ab = b - a;
                let len2 = ab.length_squared();
                if len2 <= 0.0 {
                    continue;
                }
                let t = (p - a).dot(ab) / len2;
                let held = t.clamp(0.0, 1.0);
                let d2 = p.distance_squared(a + ab * held);
                if d2 < best.0 {
                    // Past the ends of the edge the place goes on: it stays linear.
                    let t = if (k == 0 && t < 0.0) || (k == last && t > 1.0) {
                        t
                    } else {
                        held
                    };
                    best = (d2, z[0] + (z[1] - z[0]) * t);
                }
            }
            let close = (reach - best.0.sqrt()) as f32;
            let write = |at: Option<&mut ZipVertex>, side: f32| {
                if let Some(at) = at.filter(|at| close > at[0]) {
                    *at = [
                        close,
                        far(best.1, link.zip_open[0]),
                        far(link.total - best.1, link.zip_open[1]),
                        side,
                    ];
                }
            };
            let first = of.first as usize;
            write(out.get_mut(first + v), s.sign);
            if s.both
                && let Some(image) = image(&of, v)
            {
                write(out.get_mut(image as usize), -s.sign);
            }
        }
    }

    /// The slider and the stop of the zip that starts with run `i`.
    fn write_parts<'a>(
        &self,
        i: usize,
        piece: &impl Fn(usize) -> Option<ZipPiece<'a>>,
        out: &mut Vec<ZipPart>,
    ) {
        let link = &self.links[i];
        let mine = |s: &Side| self.links[s.link].group == link.group;
        let len = link.total;
        let part = |kind, z: f64, to: f64| {
            let place = |z: f64| {
                let [a, b] = [true, false].map(|first| {
                    let s = nearest_side(&self.sides, z, |s| {
                        mine(s) && (s.both || (s.sign > 0.0) == first)
                    })?;
                    // The other side of a centre is the image of the one there is.
                    between(s, z, s.both && !first, piece)
                });
                let (([a0, a1], a), ([b0, b1], b)) = (a?, b?);
                Some(([a0, a1, b0, b1], [a, b]))
            };
            let (at, to) = (place(z)?, place(to)?);
            Some(ZipPart {
                at: at.0,
                to: to.0,
                share: [at.1[0], at.1[1], to.1[0], to.1[1]],
                kind,
            })
        };
        let slider = SLIDER_AT_MM.min(0.5 * len);
        out.extend(part(SLIDER, slider, PULL_AT_MM.min(len)));
        if len >= SHORT_MM {
            out.extend(part(STOP, len - STOP_AT_MM, len));
        }
    }
}

/// Vertex `v` of a piece in the other half of the garment.
fn image(of: &ZipPiece<'_>, v: usize) -> Option<u32> {
    match of.mesh.mirror.get(v) {
        Some(&m) => Some(of.first + m),
        None => of
            .copy
            .map(|copy| copy + u32::try_from(v).unwrap_or(u32::MAX)),
    }
}

/// The side among those `which` picks that has `z` on it, or the nearest.
fn nearest_side(sides: &[Side], z: f64, which: impl Fn(&Side) -> bool) -> Option<&Side> {
    let off = |s: &Side| (z - z.clamp(s.z[0].min(s.z[1]), s.z[0].max(s.z[1]))).abs();
    sides
        .iter()
        .filter(|s| which(s))
        .min_by(|a, b| off(a).total_cmp(&off(b)))
}

/// The two vertices of the piece of `s` about `z`, in the order the zip runs, and how far
/// between them it is.
fn on_edge(s: &Side, z: f64, mesh: &SimMesh) -> Option<([u32; 2], f32)> {
    let edge = mesh.edge(s.edge);
    let steps = edge.len().checked_sub(1).filter(|&n| n > 0)?;
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )] // between 0 and the vertices of an edge
    let (k, share) = {
        let x = ((z - s.z[0]) / (s.z[1] - s.z[0])).clamp(0.0, 1.0) * steps as f64;
        let k = (x as usize).min(steps - 1);
        (k, (x - k as f64) as f32)
    };
    Some(if s.z[0] <= s.z[1] {
        ([edge[k], edge[k + 1]], share)
    } else {
        ([edge[k + 1], edge[k]], 1.0 - share)
    })
}

/// [`on_edge`] with the vertices of the garment, in the other half if `other`.
fn between<'a>(
    s: &Side,
    z: f64,
    other: bool,
    piece: &impl Fn(usize) -> Option<ZipPiece<'a>>,
) -> Option<([u32; 2], f32)> {
    let of = piece(s.piece)?;
    let (v, share) = on_edge(s, z, of.mesh)?;
    let v = if other {
        [image(&of, v[0] as usize)?, image(&of, v[1] as usize)?]
    } else {
        v.map(|v| of.first + v)
    };
    Some((v, share))
}

/// Where `z` of side `s` is as posed.
fn place_on<'a>(
    s: &Side,
    z: f64,
    piece: &impl Fn(usize) -> Option<ZipPiece<'a>>,
) -> Option<[f32; 3]> {
    let of = piece(s.piece)?;
    let (between, share) = on_edge(s, z, of.mesh)?;
    let [from, to] = between.map(|v| of.posed.get(v as usize));
    let (from, to) = (from?, to?);
    Some([0, 1, 2].map(|k| from[k] + (to[k] - from[k]) * share))
}
